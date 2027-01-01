//! LINIENFARBE UND FÜLLUNG DER ZEICHNUNG JE MASCHINEN-ART – lookOf in src/view2dRust.ts (Issue #23):
//! Laser = Farbe der Laser-Ebene der Form (eigene, sonst Standard, sonst die erste), Füll-Ebenen dazu als leicht
//! durchsichtige Fläche, gerade/ungerade je Ebene; Drehbank = eine eigene Farbe; sonst die Farbe der Fräs-Art.
//! Nur Anzeige – am G-Code ändert sich nichts. Die Materialansicht (matview.rs) hat ihr eigenes Aussehen.
use crate::project::{is_keep_out, mode_color, Project};
use crate::settings::Settings;
use crate::shapes::{shape_to_paths, truthy};
use serde_json::Value;
use crate::laserview::Flags;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

/// Deckkraft der Laser-Füllung (LASER_FILL_ALPHA in src-ui/lib.rs)
const FILL_ALPHA: f64 = 0.28;
/// Form ohne Ebene oder Ebene ohne lesbare Farbe (wie `?? "#ff4040"` in view2dRust.ts)
const LASER_DEFAULT: [u8; 4] = [0xff, 0x40, 0x40, 255];
/// Laser: „nicht bearbeiten“ (Style::Sketch in src-ui/lib.rs) kommt nicht in den G-Code und trägt deshalb keine Ebenen-Farbe
pub const SKETCH: [u8; 4] = [150, 150, 170, 217];

/// Schlüssel der Einstellungen, von denen die Farben abhängen
const LAYERS: &str = "cnc_craft_laser_layers";
const ACTIVE: &str = "cnc_craft_active_laser_layer";

/// Wie die Linien der Zeichnung aussehen
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LineLook {
    /// Fräse, Plasma, Schneideplotter: Farbe je Fräs-Art
    #[default]
    Mode,
    Lathe([u8; 4]),
    Laser(Layers),
}

/// Laser-Ebenen: Farbe und „mit Füllung“ in der Reihenfolge der Liste
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layers {
    list: Vec<([u8; 4], bool)>,
    /// Kennung an der Form → Stelle in der Liste
    ids: HashMap<String, usize>,
    active: usize,
    /// Ebenen ohne Haken „Lasern“ (laserout.rs): grau und ohne Füllung, wie alles, was nicht gefertigt wird
    off: Vec<usize>,
    /// Fräs-Bett in Schritt 2 (laserstep.rs): nur die Formen für den Laser tragen Ebenen-Farben
    pub step2: bool,
    /// Auge, Schloss und Deckkraft je Ebene (laserview.rs); leer = alles wie üblich
    veil: Vec<Flags>,
}

/// Deckung mal Deckkraft (0–1)
pub fn faded(a: u8, k: f64) -> u8 {
    (f64::from(a) * k).round() as u8
}

/// `#rgb` / `#rrggbb` → Farbe
fn css(v: Option<&Value>) -> Option<[u8; 4]> {
    let h = v?.as_str()?.trim().strip_prefix('#')?;
    let full: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
    if full.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8, 255])
}

impl Layers {
    /// `ids`: Kennungen, die nach dem Übernehmen der Datei anders heißen (Kennung an der Form → Kennung in der Liste)
    pub fn new(layers: &[Value], active: Option<usize>, renamed: &HashMap<String, String>) -> Self {
        let mut ids: HashMap<String, usize> = HashMap::new();
        for (i, l) in layers.iter().enumerate() {
            if let Some(id) = l.get("id").and_then(Value::as_str).filter(|i| !i.is_empty()) {
                ids.entry(id.to_string()).or_insert(i);
            }
        }
        let moved: Vec<(String, usize)> = renamed.iter().filter_map(|(old, new)| ids.get(new).map(|&i| (old.clone(), i))).collect();
        ids.extend(moved);
        let fill = |l: &Value| matches!(l.get("mode").and_then(Value::as_str), Some("fill" | "fill+line"));
        let list: Vec<_> = layers.iter().map(|l| (css(l.get("color")).unwrap_or(LASER_DEFAULT), fill(l))).collect();
        Layers { active: active.filter(|&a| a < list.len()).unwrap_or(0), list, ids, off: vec![], step2: false, veil: vec![] }
    }

    /// dazu die Haken „Lasern“ des Projekts
    pub fn ticks(mut self, p: &Project) -> Self {
        self.off = crate::laserout::ids(p).iter().filter_map(|id| self.ids.get(id).copied()).collect();
        self
    }

    /// dazu, was der Nutzer ausgeblendet, gesperrt oder blass gestellt hat
    pub fn view(mut self, p: &Project) -> Self {
        self.veil.clear();
        for (id, f) in crate::laserview::of(p) {
            if let Some(&i) = self.ids.get(&id) {
                self.veil.resize(self.list.len(), Flags::default());
                self.veil[i] = f;
            }
        }
        self
    }

    /// Stelle einer Ebene in der Liste
    pub fn at(&self, id: &str) -> Option<usize> {
        self.ids.get(id).copied()
    }
    /// ist irgendeine Ebene ausgeblendet oder gesperrt?
    pub fn shut(&self) -> bool {
        self.veil.iter().any(|f| f.hidden || f.locked)
    }
    /// Stelle der Ebene einer Form, wenn sie ausgeblendet oder gesperrt ist
    pub fn shut_at(&self, s: &Value) -> Option<usize> {
        let f = self.flags(s);
        self.of(s).filter(|_| f.hidden || f.locked)
    }
    pub fn unshut(&mut self, i: usize) {
        if let Some(f) = self.veil.get_mut(i) {
            (f.hidden, f.locked) = (false, false);
        }
    }

    /// Sperrzonen und in Schritt 2 das Gefräste gehören zu keiner Laser-Ebene
    fn burns(&self, s: &Value) -> bool {
        !is_keep_out(s) && !crate::laserstep::not_here(self.step2, "laser", s)
    }
    fn flags(&self, s: &Value) -> Flags {
        if self.veil.is_empty() || !self.burns(s) {
            return Flags::default();
        }
        self.of(s).and_then(|i| self.veil.get(i)).copied().unwrap_or_default()
    }
    /// ausgeblendet, kommt aber in den Auftrag
    pub fn secret(&self, s: &Value) -> bool {
        self.flags(s).hidden && crate::drawlayers::made(s) && !self.of(s).is_some_and(|i| self.off.contains(&i))
    }
    /// eigene Farbe der Ebene einer Form, auch wenn sie gerade nicht gelasert wird
    pub fn layer_color(&self, s: &Value) -> Option<[u8; 3]> {
        let c = self.of(s).filter(|_| self.burns(s)).map(|i| self.list[i].0)?;
        Some([c[0], c[1], c[2]])
    }

    /// Ebene einer Form (layerForShape)
    fn of(&self, s: &Value) -> Option<usize> {
        let own = s.get("laserLayerId").and_then(Value::as_str).and_then(|id| self.ids.get(id).copied());
        own.or((!self.list.is_empty()).then_some(self.active))
    }
}

impl LineLook {
    /// Farben einer Projektdatei mit ihren eigenen Ebenen (Vorschaubild der Startseite)
    pub fn of_file(p: &Project) -> Self {
        match p.bed_mode(p.active) {
            "laser" => Self::Laser(Layers::new(p.data.get("laserLayers").and_then(Value::as_array).map_or(&[], Vec::as_slice), None, &HashMap::new()).ticks(p).view(p)),
            "lathe" => Self::lathe(false),
            _ => Self::Mode,
        }
    }

    pub fn lathe(light: bool) -> Self {
        Self::Lathe(if light { [0x1a, 0x6f, 0xb5, 255] } else { [0x36, 0xb3, 0xff, 255] })
    }

    /// Auge, Schloss und Deckkraft der Laser-Ebene einer Form; ohne Laser-Bett wie üblich
    pub fn flags(&self, s: &Value) -> Flags {
        if let Self::Laser(l) = self { l.flags(s) } else { Flags::default() }
    }

    /// Linienfarbe einer Form, auf einer blassen Laser-Ebene durchsichtiger
    pub fn color(&self, s: &Value) -> [u8; 4] {
        let c = self.plain_color(s);
        [c[0], c[1], c[2], faded(c[3], f64::from(self.flags(s).fade) / 100.0)]
    }

    fn plain_color(&self, s: &Value) -> [u8; 4] {
        // Zeichen-Ebene „nur Zeichnung“: grau, egal welche Bahn-Art
        if crate::drawlayers::off(s) {
            return SKETCH;
        }
        match self {
            Self::Mode if crate::laserstep::flag(s) => crate::laserstep::COLOR,
            Self::Laser(l) if crate::laserstep::not_here(l.step2, "laser", s) => SKETCH,
            Self::Mode => mode_color(s.get("millingMode").and_then(Value::as_str).unwrap_or("")),
            Self::Lathe(_) if truthy(s.get("noMill")) => SKETCH,
            Self::Lathe(c) => *c,
            Self::Laser(l) => l.of(s).map_or(LASER_DEFAULT, |i| if l.off.contains(&i) { SKETCH } else { l.list[i].0 }),
        }
    }

    /// Rahmen eines Bildes: beim Laser die Farbe seiner Ebene, sonst None (grau)
    pub fn image_color(&self, s: &Value) -> Option<[u8; 4]> {
        matches!(self, Self::Laser(_)).then(|| self.color(s))
    }

    /// Flächen der Füll-Ebenen (nur Laser): je Ebene ein Fächer aus Dreiecken über alle geschlossenen Umrisse. Die
    /// Grafikkarte zählt gerade/ungerade, deshalb dürfen sich die Dreiecke und die Umrisse beliebig überdecken. Liegen Formen
    /// einer Laser-Ebene auf verschieden blassen Zeichen-Ebenen, bekommt jede Deckkraft ihren eigenen Fächer
    pub fn fills(&self, shapes: &[Value], paint: &crate::drawlayers::Paint) -> Fills {
        let mut out = Fills::default();
        let Self::Laser(l) = self else { return out };
        if !l.list.iter().any(|x| x.1) {
            return out;
        }
        let part = |_: usize, shapes: &[Value]| {
            let mut per: BTreeMap<(usize, u8), Vec<[f32; 2]>> = BTreeMap::new();
            for s in shapes {
                let Some(i) = l.of(s).filter(|&i| l.list[i].1 && !l.off.contains(&i)) else { continue };
                let skip = !crate::drawlayers::made(s) || is_keep_out(s) || crate::laserstep::not_here(l.step2, "laser", s) || s.get("type").and_then(Value::as_str) == Some("image") || l.flags(s).hidden;
                if skip {
                    continue;
                }
                let fade = faded(255, f64::from(l.flags(s).fade) / 100.0 * f64::from(paint.fade(s)));
                for p in shape_to_paths(s).iter().filter(|p| p.closed) {
                    let pts: Vec<[f32; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x as f32, q.y as f32]).collect();
                    for w in pts.windows(2).skip(1) {
                        per.entry((i, fade)).or_default().extend([pts[0], w[0], w[1]]);
                    }
                }
            }
            per
        };
        let mut per: BTreeMap<(usize, u8), Vec<[f32; 2]>> = BTreeMap::new();
        for (k, tris) in crate::many::parts(shapes, part).into_iter().flatten() {
            per.entry(k).or_default().extend(tris);
        }
        for ((i, fade), tris) in per {
            let c = l.list[i].0;
            out.groups.push((tris.len() as u32, [c[0], c[1], c[2], (f64::from(fade) * FILL_ALPHA).round() as u8]));
            out.pts.extend(tris);
        }
        out
    }
}

/// Füllungen für die Grafikkarte: alle Dreiecke hintereinander (Welt-Pixel), dazu je Ebene Zahl der Punkte und Farbe
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fills {
    pub pts: Vec<[f32; 2]>,
    pub groups: Vec<(u32, [u8; 4])>,
}

/// Fingerabdruck von allem außer den Formen, wovon die Farben abhängen (billig: keine Formen, kein JSON lesen)
fn key(st: &Settings, mode: &str, light: bool) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (mode, light).hash(&mut h);
    if mode == "laser" {
        (st.get(LAYERS), st.get(ACTIVE)).hash(&mut h);
    }
    h.finish()
}

impl crate::App {
    fn line_key(&self, st: &Settings) -> u64 {
        key(st, self.project.bed_mode(self.project.active), self.a2.light)
    }

    /// Aussehen der Linien für das aktive Bett; merkt sich, wofür es gilt
    pub(crate) fn line_look(&mut self) -> LineLook {
        let st = Settings::load();
        self.a2.line_key = self.line_key(&st);
        let mode = self.project.bed_mode(self.project.active);
        let mut default = None;
        let look = match mode {
            "laser" => {
                let (layers, active, renamed) = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.laser_layers();
                default = active.and_then(|i| Some(layers.get(i)?["id"].as_str()?.to_string()));
                LineLook::Laser(Layers { step2: self.project.laser_step(), ..Layers::new(&layers, active, &renamed).ticks(&self.project).view(&self.project) })
            }
            "lathe" => LineLook::lathe(self.a2.light),
            _ => LineLook::Mode,
        };
        // Fang, Klicks und Auswahl fragen denselben Stand
        if mode != "laser" && !crate::laserview::of(&self.project).is_empty() {
            let (layers, active, _) = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.laser_layers();
            default = active.and_then(|i| Some(layers.get(i)?["id"].as_str()?.to_string()));
        }
        crate::laserview::set_now(&self.project, &look, default);
        look
    }

    /// vor jedem Bild: Ebene umgefärbt, andere Standard-Ebene, andere Maschinen-Art oder anderes Thema → neu zeichnen
    pub(crate) fn line_frame(&mut self) {
        if self.line_key(&Settings::load()) != self.a2.line_key {
            self.refresh(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layers() -> Vec<Value> {
        vec![
            json!({"id": "L1", "color": "#ffb020", "mode": "fill"}),
            json!({"id": "L2", "color": "#3d8bff", "mode": "line"}),
            json!({"id": "L3", "color": "#ff4040", "mode": "line"}),
        ]
    }
    fn laser(active: usize) -> LineLook {
        LineLook::Laser(Layers::new(&layers(), Some(active), &HashMap::new()))
    }
    fn rect(mode: &str, layer: Option<&str>) -> Value {
        let mut s = json!({"type": "rect", "x": 0.0, "y": 0.0, "w": 20.0, "h": 10.0, "millingMode": mode});
        if let Some(l) = layer {
            s["laserLayerId"] = json!(l);
        }
        s
    }

    /// Issue #23: beim Laser zählt die Ebene, nicht „außen“ (blau) oder „innen“ (orange)
    #[test]
    fn laser_lines_have_the_colour_of_their_layer() {
        for m in ["outside", "inside", "on-line"] {
            assert_eq!(laser(0).color(&rect(m, Some("L3"))), [0xff, 0x40, 0x40, 255]);
            assert_eq!(laser(0).color(&rect(m, Some("L2"))), [0x3d, 0x8b, 0xff, 255]);
            // ohne eigene oder mit unbekannter Ebene: die Standard-Ebene
            assert_eq!(laser(1).color(&rect(m, None)), [0x3d, 0x8b, 0xff, 255]);
            assert_eq!(laser(0).color(&rect(m, Some("weg"))), [0xff, 0xb0, 0x20, 255]);
        }
        // gar keine Ebenen: Rot wie in der App
        assert_eq!(LineLook::Laser(Layers::default()).color(&rect("inside", None)), LASER_DEFAULT);
    }

    /// ganzer Weg: Projekt mit eigenen Ebenen, deren Kennungen in der Bibliothek schon anders vergeben sind
    #[test]
    fn project_file_is_drawn_in_layer_colours() {
        let shapes = json!([rect("outside", Some("L1")), rect("inside", Some("L2")), rect("inside", None)]);
        let file = json!({"format": "cnc-craft-project", "version": 1, "machineMode": "laser", "shapes": shapes,
            "laserLayers": [{"id": "L1", "name": "Eigen A", "color": "#123456", "mode": "line", "power": 11}, {"id": "L2", "name": "Eigen B", "color": "#abcdef", "mode": "fill", "power": 12}]});
        let p = Project::parse(&file.to_string()).ok().unwrap();
        assert_eq!(p.bed_mode(p.active), "laser");
        let st = Settings::from_map(HashMap::from([(LAYERS.to_string(), json!(layers()).to_string()), (ACTIVE.to_string(), "L2".to_string())]));
        let tx = crate::texts::Texts::new("en");
        let job = crate::gcode::Job { project: &p, settings: &st, tx: &tx, grbl: None };
        let (l, a, r) = job.laser_layers();
        let look = LineLook::Laser(Layers::new(&l, a, &r));
        // dieselben Ebenen und Zuordnungen wie beim Rechnen
        let lib = job.libraries();
        assert_eq!((&l, a), (&lib.layers, lib.layer));
        let cols: Vec<[u8; 4]> = p.shapes().iter().map(|s| look.color(s)).collect();
        assert_eq!(cols, [[0x12, 0x34, 0x56, 255], [0xab, 0xcd, 0xef, 255], [0x3d, 0x8b, 0xff, 255]]);
        for (s, b) in p.shapes().iter().zip(&lib.bed) {
            let want = crate::costwin::layer_for(&lib.layers, lib.layer, b).unwrap();
            assert_eq!(look.color(s), css(want.get("color")).unwrap());
        }
        let (segs, _) = p.segments(&look);
        assert!(segs.iter().all(|g| cols.contains(&g.rgba)) && segs.len() == 12);
        // Vorschaubild der Startseite: die Ebenen der Datei
        assert_eq!(LineLook::of_file(&p).color(&p.shapes()[0]), [0x12, 0x34, 0x56, 255]);
    }

    #[test]
    fn renamed_layer_of_the_file_is_found() {
        let r = HashMap::from([("L9".to_string(), "L3".to_string()), ("L1".to_string(), "L2".to_string())]);
        let l = LineLook::Laser(Layers::new(&layers(), Some(0), &r));
        assert_eq!(l.color(&rect("outside", Some("L9"))), [0xff, 0x40, 0x40, 255]);
        assert_eq!(l.color(&rect("outside", Some("L1"))), [0x3d, 0x8b, 0xff, 255]);
    }

    #[test]
    fn mill_keeps_the_mode_colours_and_the_lathe_has_its_own() {
        assert_eq!(LineLook::Mode.color(&rect("outside", Some("L3"))), mode_color("outside"));
        assert_eq!(LineLook::Mode.image_color(&rect("outside", None)), None);
        assert_eq!(LineLook::lathe(false).color(&rect("outside", None)), [0x36, 0xb3, 0xff, 255]);
        assert_eq!(LineLook::lathe(true).color(&rect("inside", None)), [0x1a, 0x6f, 0xb5, 255]);
    }

    #[test]
    fn shapes_left_out_of_the_job_have_no_layer_colour_and_no_fill() {
        let mut s = rect("outside", Some("L1"));
        s["noMill"] = json!(true);
        assert_eq!(laser(0).color(&s), SKETCH);
        assert_eq!(laser(0).fills(&[s], &Default::default()), Fills::default());
    }

    /// Ebene ohne Haken „Lasern“: grau, ohne Füllung; auch für Formen, die über die Standard-Ebene dazugehören
    #[test]
    fn layers_without_the_tick_are_grey() {
        let mut p = Project::parse(&json!({"format": "cnc-craft-project", "version": 1, "machineMode": "laser", "shapes": [], "laserLayers": layers(), "laserOff": ["L1"]}).to_string()).ok().unwrap();
        let look = |p: &Project| LineLook::Laser(Layers::new(&layers(), Some(0), &HashMap::new()).ticks(p));
        let l = look(&p);
        assert_eq!((l.color(&rect("outside", Some("L1"))), l.color(&rect("outside", None))), (SKETCH, SKETCH));
        assert_eq!(l.color(&rect("outside", Some("L3"))), [0xff, 0x40, 0x40, 255]);
        assert_eq!(l.fills(&[rect("outside", Some("L1"))], &Default::default()), Fills::default());
        assert_eq!(LineLook::of_file(&p).color(&rect("outside", Some("L1"))), SKETCH);
        p.data.shift_remove("laserOff");
        assert_eq!(look(&p), laser(0));
    }

    /// nur Füll-Ebenen und nur geschlossene Umrisse; die Fläche stimmt auch mit Loch (gerade/ungerade)
    #[test]
    fn only_fill_layers_are_filled() {
        let line = json!({"type": "polyline", "closed": false, "points": [{"x": 0, "y": 0}, {"x": 5, "y": 5}, {"x": 9, "y": 0}], "laserLayerId": "L1"});
        let f = laser(1).fills(&[rect("outside", Some("L1")), rect("outside", Some("L3")), rect("outside", None), line.clone()], &Default::default());
        assert_eq!(f.groups, vec![(6, [0xff, 0xb0, 0x20, 71])]);
        assert_eq!(f.pts.len(), 6);
        // viele Formen auf mehreren Kernen (many.rs): dieselben Dreiecke in derselben Reihenfolge
        let many: Vec<Value> = (0..12_000)
            .map(|i| {
                let mut s = rect("outside", Some(if i % 2 == 0 { "L1" } else { "L3" }));
                s["x"] = json!(i);
                s
            })
            .collect();
        let f = laser(1).fills(&many, &Default::default());
        let one: Vec<[f32; 2]> = many.iter().flat_map(|s| laser(1).fills(std::slice::from_ref(s), &Default::default()).pts).collect();
        assert_eq!((f.groups.len(), f.pts.len()), (1, 6 * 6_000));
        assert_eq!(f.pts, one);
        assert_eq!(laser(1).fills(&[line], &Default::default()), Fills::default());
        assert_eq!(LineLook::Mode.fills(&[rect("pocket", Some("L1"))], &Default::default()), Fills::default());
    }

    #[test]
    fn key_follows_layers_mode_and_theme() {
        let st = |l: &str, a: &str| Settings::from_map(HashMap::from([(LAYERS.to_string(), l.to_string()), (ACTIVE.to_string(), a.to_string())]));
        let k = key(&st("[1]", "L1"), "laser", false);
        assert_eq!(k, key(&st("[1]", "L1"), "laser", false));
        assert_ne!(k, key(&st("[2]", "L1"), "laser", false));
        assert_ne!(k, key(&st("[1]", "L2"), "laser", false));
        assert_ne!(k, key(&st("[1]", "L1"), "mill", false));
        assert_ne!(k, key(&st("[1]", "L1"), "laser", true));
        // Fräse: andere Laser-Ebenen gehen sie nichts an
        assert_eq!(key(&st("[1]", "L1"), "mill", false), key(&st("[2]", "L2"), "mill", false));
    }
}
