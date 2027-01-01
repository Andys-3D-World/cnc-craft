//! ANSICHT DER LASER-EBENEN (Issue #45): Auge, Schloss und Deckkraft je Laser-Ebene, dazu die Farbe der Auswahl (Issue #47).
//!
//! Alles hier ist nur Anzeige und Schutz vor Versehen, der Auftrag bleibt gleich. Das unterscheidet das Auge vom Schalter
//! „Lasern“ (laserout.rs) und von den Zeichen-Ebenen (drawlayers.rs), deren ausgeblendete Teile nicht gefertigt werden.
//! Weil Unsichtbares also trotzdem gelasert wird, steht es unten links auf der Zeichenfläche, in der Liste und in den Hinweisen
//! zum Auftrag (gcode.rs).
//!
//! Im Projekt steht je Ebene nur, was vom Üblichen abweicht (`laserView`). Welche Ebene eine Form ohne eigene hat, hängt von
//! der Standard-Ebene ab, deshalb gibt es keinen Merker an der Form. Bearbeiten und Zeichnen fragen `NOW`: den Stand des
//! aktiven Bettes vom letzten Neuzeichnen (App::line_look). Rechnungen für die Maschine dürfen hier nichts fragen.
use crate::drawlayers::{self, Paint};
use crate::linelook::LineLook;
use crate::project::{not_shown, Project};
use crate::App;
use eframe::egui::Color32;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashSet;

/// Feld der Projektdatei
pub const KEY: &str = "laserView";
const MAX: usize = 500;
/// kleinste Deckkraft in Prozent: ganz weg geht mit dem Auge, eine unsichtbare Form zum Anklicken wäre eine Falle
pub const MIN_FADE: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flags {
    pub hidden: bool,
    pub locked: bool,
    /// Deckkraft in Prozent
    pub fade: u8,
}
impl Default for Flags {
    fn default() -> Self {
        Flags { hidden: false, locked: false, fade: 100 }
    }
}

/// Deckkraft aus einer Datei: alles Unbrauchbare heißt „voll“
pub fn clean_fade(v: Option<&Value>) -> u8 {
    v.and_then(Value::as_f64).filter(|v| v.is_finite()).map_or(100, |v| v.round().clamp(MIN_FADE.into(), 100.0) as u8)
}

fn parse(v: Option<&Value>) -> Vec<(String, Flags)> {
    let mut out: Vec<(String, Flags)> = vec![];
    for o in v.and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = o["id"].as_str().filter(|i| (1..=64).contains(&i.len())) else { continue };
        if out.len() < MAX && !out.iter().any(|x| x.0 == id) {
            out.push((id.into(), Flags { hidden: o["hidden"] == true, locked: o["locked"] == true, fade: clean_fade(o.get("opacity")) }));
        }
    }
    out
}

fn text(list: &[(String, Flags)]) -> Option<Value> {
    let l: Vec<Value> = list
        .iter()
        .filter(|x| x.1 != Flags::default())
        .map(|(id, f)| {
            let mut o = json!({ "id": id });
            for (k, _) in [("hidden", f.hidden), ("locked", f.locked)].iter().filter(|x| x.1) {
                o[*k] = true.into();
            }
            if f.fade < 100 {
                o["opacity"] = f.fade.into();
            }
            o
        })
        .collect();
    (!l.is_empty()).then_some(Value::Array(l))
}

/// was vom Üblichen abweicht: Kennung der Ebene und ihre Schalter
pub fn of(p: &Project) -> Vec<(String, Flags)> {
    parse(p.data.get(KEY))
}

pub fn flags(list: &[(String, Flags)], id: &str) -> Flags {
    list.iter().find(|x| x.0 == id).map(|x| x.1).unwrap_or_default()
}

/// Was nach einer Änderung im Projekt steht (None = nichts): `ids` = die Ebenen, `f` bekommt Kennung und Schalter.
/// Der Schritt dazu: Editor::set_laser_view
pub fn with(p: &Project, ids: &[&str], f: impl Fn(&str, &mut Flags)) -> Option<Value> {
    let mut l = of(p);
    for id in ids {
        if !l.iter().any(|x| x.0 == *id) {
            l.push((id.to_string(), Flags::default()));
        }
    }
    l.iter_mut().filter(|x| ids.contains(&x.0.as_str())).for_each(|x| f(&x.0, &mut x.1));
    text(&l)
}

/// Datei: nur Ebenen nennen, die auch darin stehen (wie laserout::for_file)
pub fn for_file(d: &mut Map<String, Value>) {
    let has = |id: &str| d.get("laserLayers").and_then(Value::as_array).is_some_and(|l| l.iter().any(|x| x["id"] == id));
    let l: Vec<(String, Flags)> = parse(d.get(KEY)).into_iter().filter(|x| has(&x.0)).collect();
    match text(&l) {
        Some(v) => drop(d.insert(KEY.into(), v)),
        None => drop(d.shift_remove(KEY)),
    }
}

// ------------------------------------------------------------------ Stand beim Zeichnen und Bearbeiten

#[derive(Default)]
struct Now {
    look: LineLook,
    paint: Paint,
    /// Kennung der Standard-Ebene, auch wenn das aktive Bett keinen Laser hat (für die anderen Betten)
    default: Option<String>,
}
thread_local! {
    static NOW: RefCell<Now> = RefCell::default();
    static TURN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
/// Zählt weiter, sobald ein neuer Stand gemerkt ist: wer sich eine Antwort von hier aufhebt, fragt danach
pub fn turn() -> u64 {
    TURN.get()
}

/// Stand des aktiven Bettes merken (App::line_look, bei jedem Neuzeichnen)
pub fn set_now(p: &Project, look: &LineLook, default: Option<String>) {
    NOW.with(|n| *n.borrow_mut() = Now { look: look.clone(), paint: Paint::of(p), default });
    TURN.set(TURN.get() + 1);
}

/// Was auf einem anderen Bett wegen seiner Laser-Ebene nicht zu sehen ist. Dort fehlt `LineLook`, Kennungen reichen
pub fn gone_on(p: &Project, bed: usize) -> impl Fn(&Value) -> bool {
    let ids: HashSet<String> = if p.machine_mode(bed) == "laser" { of(p).into_iter().filter(|x| x.1.hidden).map(|x| x.0).collect() } else { HashSet::new() };
    let default = NOW.with(|n| n.borrow().default.as_ref().is_some_and(|d| ids.contains(d)));
    move |s| !ids.is_empty() && !crate::project::is_keep_out(s) && s["laserLayerId"].as_str().map_or(default, |i| ids.contains(i))
}

/// auf einer ausgeblendeten Laser-Ebene (wird trotzdem gelasert)
pub fn hidden(s: &Value) -> bool {
    NOW.with(|n| n.borrow().look.flags(s).hidden)
}
/// Gerade nicht zu sehen: verdeckte Seite, ausgeblendete Zeichen-Ebene oder Laser-Ebene. Für Anzeige, Fang und Klicks
pub fn unseen(s: &Value) -> bool {
    not_shown(s) || hidden(s)
}
/// So viele Formen sind ausgeblendet und werden trotzdem gelasert
pub fn in_secret(shapes: &[Value]) -> usize {
    NOW.with(|n| match &n.borrow().look {
        LineLook::Laser(l) if l.shut() => shapes.iter().filter(|s| l.secret(s)).count(),
        _ => 0,
    })
}
/// Darf kein Befehl die Form ändern? Gesperrte oder ausgeblendete Zeichen-Ebene oder Laser-Ebene
pub fn frozen(s: &Value) -> bool {
    drawlayers::frozen(s) || NOW.with(|n| {
        let f = n.borrow().look.flags(s);
        f.hidden || f.locked
    })
}
/// Deckkraft eines Bildes (0–1): die seiner Laser-Ebene mal die seiner Zeichen-Ebene
pub fn alpha(s: &Value) -> f32 {
    NOW.with(|n| {
        let n = n.borrow();
        f32::from(n.look.flags(s).fade) / 100.0 * n.paint.fade(s)
    })
}

/// Neues auf einer ausgeblendeten oder gesperrten Ebene: Die Ebene geht wieder auf, sonst verschwände das eben Gezeichnete sofort
/// oder ließe sich nicht mehr anfassen. Auf eine andere Ebene legen wäre falsch, dort gelten andere Leistungen.
/// Gibt den alten und den neuen Eintrag des Projekts für den Schritt
pub fn settle(p: &mut Project, before: &[Value]) -> Option<(Option<Value>, Option<Value>)> {
    NOW.with(|n| {
        let mut n = n.borrow_mut();
        let LineLook::Laser(l) = &mut n.look else { return None };
        if !l.shut() {
            return None;
        }
        let was: HashSet<&str> = before.iter().filter_map(|s| s["id"].as_str()).collect();
        let new = p.shapes().iter().filter(|s| s["id"].as_str().is_some_and(|i| !was.contains(i)));
        let open: HashSet<usize> = new.filter_map(|s| l.shut_at(s)).collect();
        if open.is_empty() {
            return None;
        }
        let mut list = of(p);
        for x in list.iter_mut().filter(|x| l.at(&x.0).is_some_and(|i| open.contains(&i))) {
            (x.1.hidden, x.1.locked) = (false, false);
        }
        open.iter().for_each(|&i| l.unshut(i));
        let (old, now) = (p.data.get(KEY).cloned(), text(&list));
        match &now {
            Some(v) => drop(p.data.insert(KEY.into(), v.clone())),
            None => drop(p.data.shift_remove(KEY)),
        }
        Some((old, now))
    })
}

impl App {
    /// Auge oder Schloss mehrerer Laser-Ebenen (Kennungen), ein Schritt zurück
    pub(crate) fn laser_view_set(&mut self, ids: &[String], f: impl Fn(&str, &mut Flags)) {
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let now = with(&self.project, &ids, f);
        self.ed.set_laser_view(&mut self.project, now);
        self.refresh(false);
        // was nicht mehr zu sehen oder fest ist, bleibt nicht ausgewählt (Entf, Pfeiltasten)
        self.ed.sel.retain(|&i| self.project.shapes().get(i).is_some_and(drawlayers::free));
    }
    /// Deckkraft einer Laser-Ebene; nur Anzeige und deshalb kein Schritt
    pub(crate) fn laser_fade(&mut self, id: &str, v: u8) {
        match with(&self.project, &[id], |_, f| f.fade = v) {
            Some(x) => drop(self.project.data.insert(KEY.into(), x)),
            None => drop(self.project.data.shift_remove(KEY)),
        }
        self.refresh(false);
    }
}

// ------------------------------------------------------------------ Farbe der Auswahl

/// Farben für den Rahmen einer Auswahl
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Frame {
    /// Farbe der gemeinsamen Laser-Ebene; None = mehrere Ebenen
    pub laser: Option<[u8; 3]>,
    /// Farbe der gemeinsamen Zeichen-Ebene, nur wenn die Zeichnung in deren Farben gezeigt wird
    pub drawing: Option<[u8; 3]>,
}

/// None = kein Laser-Bett: dort bleibt der Rahmen grün
pub fn frame<'a>(sel: impl Iterator<Item = &'a Value>) -> Option<Frame> {
    NOW.with(|n| {
        let n = n.borrow();
        let LineLook::Laser(l) = &n.look else { return None };
        let mut out: Option<Frame> = None;
        for s in sel {
            let f = Frame { laser: l.layer_color(s), drawing: n.paint.layer(s) };
            out = Some(match out {
                None => f,
                Some(o) => Frame { laser: o.laser.filter(|_| o.laser == f.laser), drawing: o.drawing.filter(|_| o.drawing == f.drawing) },
            });
            if out == Some(Frame::default()) {
                break;
            }
        }
        Some(out.unwrap_or_default())
    })
}

/// Farbe einer Ebene so, dass sie als dünne Linie zu sehen ist: Schwarz auf Dunkel wird heller, Gelb auf Hell dunkler
pub fn readable(c: [u8; 3], light: bool) -> Color32 {
    let y = (0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])) / 255.0;
    let (lo, hi) = if light { (0.0, 0.5) } else { (0.38, 1.0) };
    let k = |v: u8| {
        let v = f32::from(v) / 255.0;
        let v = if y < lo { v + (1.0 - v) * (lo - y) / (1.0 - y) } else if y > hi { v * hi / y } else { v };
        (v * 255.0).round() as u8
    };
    Color32::from_rgb(k(c[0]), k(c[1]), k(c[2]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::gcode::Job;
    use crate::settings::Settings;
    use crate::texts::Texts;

    fn lib() -> Value {
        json!([
            { "id": "a", "name": "Engrave", "mode": "fill", "color": "#3388ff", "power": 40, "speed": 3000 },
            { "id": "b", "name": "Cut", "mode": "line", "color": "#ff4040", "power": 90, "speed": 300 },
        ])
    }
    fn st(active: &str) -> Settings {
        Settings::from_map([("cnc_craft_laser_layers".to_string(), lib().to_string()), ("cnc_craft_active_laser_layer".to_string(), active.to_string())].into_iter().collect())
    }
    fn rect(id: &str, x: f64, layer: Option<&str>) -> Value {
        let mut s = json!({ "id": id, "type": "rect", "x": x, "y": 40, "w": 60, "h": 40 });
        if let Some(l) = layer {
            s["laserLayerId"] = json!(l);
        }
        s
    }
    fn proj(shapes: Vec<Value>) -> Project {
        Project::parse(&json!({ "format": "cnc-craft-project", "version": 1, "machineMode": "laser", "shapes": shapes }).to_string()).ok().unwrap()
    }
    /// wie App::line_look
    fn look(p: &Project, active: usize) -> LineLook {
        let list = lib();
        let l = LineLook::Laser(crate::linelook::Layers::new(list.as_array().unwrap(), Some(active), &Default::default()).ticks(p).view(p));
        set_now(p, &l, Some(if active == 0 { "a" } else { "b" }.into()));
        l
    }
    fn set(p: &mut Project, e: &mut Editor, id: &str, f: impl Fn(&mut Flags)) {
        let now = with(p, &[id], |_, x| f(x));
        e.set_laser_view(p, now);
    }

    #[test]
    fn the_job_stays_the_same() {
        let mut p = proj(vec![rect("r", 40.0, Some("a")), rect("q", 200.0, Some("b")), rect("n", 400.0, None)]);
        let mut e = Editor::new(1);
        let st = st("b");
        let job = |p: &Project| Job { project: p, settings: &st, tx: &Texts::new("en"), grbl: None }.make().ok().unwrap();
        let full = job(&p);
        assert!(full.gcode.is_some());
        set(&mut p, &mut e, "b", |f| *f = Flags { hidden: true, locked: true, fade: 30 });
        let now = job(&p);
        assert_eq!(now.gcode, full.gcode);
        // unsichtbar, aber im Auftrag: das steht in den Hinweisen (die Form ohne eigene Ebene zählt mit)
        assert_eq!(now.warnings.len(), full.warnings.len() + 1);
        assert!(now.warnings.iter().any(|w| w.starts_with("2 shape") && w.contains("Cut")), "{:?}", now.warnings);
        // ohne Haken „Lasern“ wird sie nicht gelasert, dann ist nur das wichtig
        e.set_laser_out(&mut p, "b", false);
        assert!(!job(&p).warnings.iter().any(|w| w.contains("hidden")));
        // nur gesperrt: kein Hinweis
        e.set_laser_out(&mut p, "b", true);
        set(&mut p, &mut e, "b", |f| *f = Flags { locked: true, ..Default::default() });
        assert_eq!(job(&p).warnings.len(), full.warnings.len());
    }

    #[test]
    fn hidden_and_locked_layers_are_safe_from_commands() {
        let mut p = proj(vec![rect("r", 40.0, Some("a")), rect("q", 200.0, Some("b")), rect("n", 400.0, None)]);
        let mut e = Editor::new(1);
        look(&p, 1);
        assert!(p.shapes().iter().all(|s| !unseen(s) && !frozen(s) && drawlayers::free(s)));
        set(&mut p, &mut e, "b", |f| f.locked = true);
        look(&p, 1);
        // gesperrt: zu sehen, aber fest – auch die Form auf der Standard-Ebene
        assert_eq!(p.shapes().iter().map(frozen).collect::<Vec<_>>(), [false, true, true]);
        assert!(!p.shapes().iter().any(unseen));
        e.sel = [0, 1, 2].into();
        let was = p.shapes().to_vec();
        e.change(&mut p, |l, _, _| l.iter_mut().for_each(|s| s["x"] = json!(1)));
        assert_eq!((&p.shapes()[0]["x"], &p.shapes()[1], &p.shapes()[2]), (&json!(1), &was[1], &was[2]));
        assert_eq!(e.sel, [0].into());
        // ausgeblendet: weder zu sehen noch zu ändern; Sperrzonen bleiben immer da
        set(&mut p, &mut e, "b", |f| f.hidden = true);
        look(&p, 1);
        assert_eq!(p.shapes().iter().map(unseen).collect::<Vec<_>>(), [false, true, true]);
        let mut zone = rect("z", 0.0, None);
        zone["keepOut"] = json!({ "height": 10 });
        assert!(!unseen(&zone) && !frozen(&zone));
        // jeder Klick ist ein Schritt zurück
        assert!(e.undo(&mut p) && e.undo(&mut p) && e.undo(&mut p));
        assert!(of(&p).is_empty() && p.shapes()[0]["x"] == 40.0);
        // ein Fräs-Bett kennt die Laser-Ebenen nicht
        set_now(&p, &LineLook::Mode, None);
        assert!(!p.shapes().iter().any(|s| unseen(s) || frozen(s)));
        assert_eq!(frame(p.shapes().iter()), None);
    }

    #[test]
    fn drawing_on_a_closed_layer_opens_it() {
        let mut p = proj(vec![rect("r", 40.0, Some("a")), rect("q", 200.0, Some("b"))]);
        let mut e = Editor::new(1);
        let both = with(&p, &["a", "b"], |_, f| *f = Flags { hidden: true, locked: true, fade: 50 });
        e.set_laser_view(&mut p, both);
        look(&p, 1);
        // eine Änderung ohne neue Form lässt alles zu
        let steps = e.steps().len();
        e.change(&mut p, |l, _, _| l[0]["x"] = json!(5));
        assert_eq!(e.steps().len(), steps);
        // Neues ohne eigene Ebene kommt auf die Standard-Ebene „b“: Sie geht auf, „a“ bleibt zu, die Deckkraft bleibt
        e.change(&mut p, |l, sel, _| {
            l.push(rect("new", 300.0, None));
            *sel = [2].into();
        });
        assert_eq!(of(&p), [("a".into(), Flags { hidden: true, locked: true, fade: 50 }), ("b".into(), Flags { fade: 50, ..Default::default() })]);
        assert_eq!(e.sel, [2].into());
        assert!(e.notes.iter().any(|m| m.key == "laser.view.opened"));
        // ein Schritt zusammen mit der Form
        assert!(e.undo(&mut p));
        assert_eq!(p.shapes().len(), 2);
        assert!(flags(&of(&p), "b").hidden);
        assert!(e.redo(&mut p));
        assert!(!flags(&of(&p), "b").hidden && p.shapes().len() == 3);
    }

    #[test]
    fn colours_fade_and_the_file_stays_small() {
        let mut p = proj(vec![rect("r", 40.0, Some("a")), rect("q", 200.0, Some("b"))]);
        let mut e = Editor::new(1);
        assert_eq!(look(&p, 0).color(&p.shapes()[0]), [0x33, 0x88, 0xff, 255]);
        set(&mut p, &mut e, "a", |f| f.fade = 40);
        let l = look(&p, 0);
        assert_eq!(l.color(&p.shapes()[0]), [0x33, 0x88, 0xff, 102]);
        assert_eq!(l.color(&p.shapes()[1])[3], 255);
        assert!((alpha(&p.shapes()[0]) - 0.4).abs() < 1e-6 && alpha(&p.shapes()[1]) == 1.0);
        // Fläche der Füll-Ebene mit, ausgeblendet gar nicht
        let full = LineLook::Laser(crate::linelook::Layers::new(lib().as_array().unwrap(), Some(0), &Default::default())).fills(p.shapes(), &Paint::default());
        let a = [&l.fills(p.shapes(), &Paint::default()), &full].map(|f| f64::from(f.groups[0].1[3]));
        assert!((a[0] - a[1] * 0.4).abs() <= 1.0, "{a:?}");
        set(&mut p, &mut e, "a", |f| f.hidden = true);
        assert!(look(&p, 0).fills(p.shapes(), &Paint::default()).pts.is_empty());
        assert_eq!(p.data[KEY], json!([{ "id": "a", "hidden": true, "opacity": 40 }]));
        // alles wieder wie üblich: nichts bleibt im Projekt
        set(&mut p, &mut e, "a", |f| *f = Flags::default());
        assert!(!p.data.contains_key(KEY));
        // Unsinn aus einer fremden Datei
        let odd = json!([{ "id": "a", "opacity": -5 }, { "id": "a", "hidden": true }, { "id": "" }, 7, { "id": "c", "opacity": "x", "locked": 1 }]);
        assert_eq!(parse(Some(&odd)), [("a".into(), Flags { fade: MIN_FADE, ..Default::default() }), ("c".into(), Flags::default())]);
        // Datei: nur Ebenen, die auch darin stehen
        let mut d = json!({ "laserLayers": [{ "id": "b" }], KEY: [{ "id": "a", "hidden": true }, { "id": "b", "locked": true }] }).as_object().unwrap().clone();
        for_file(&mut d);
        assert_eq!(d[KEY], json!([{ "id": "b", "locked": true }]));
        d["laserLayers"] = json!([]);
        for_file(&mut d);
        assert!(!d.contains_key(KEY));
    }

    #[test]
    fn frame_of_the_selection() {
        let mut p = proj(vec![rect("r", 40.0, Some("a")), rect("q", 200.0, Some("b")), rect("n", 400.0, None)]);
        look(&p, 1);
        let of = |p: &Project, l: &[usize]| frame(l.iter().map(|&i| &p.shapes()[i])).unwrap();
        assert_eq!(of(&p, &[0]), Frame { laser: Some([0x33, 0x88, 0xff]), drawing: None });
        // die Standard-Ebene zählt wie eine eigene
        assert_eq!(of(&p, &[1, 2]).laser, Some([0xff, 0x40, 0x40]));
        assert_eq!(of(&p, &[0, 1]).laser, None);
        // eine ausgeschaltete oder blasse Ebene behält hier ihre Farbe
        let mut e = Editor::new(1);
        e.set_laser_out(&mut p, "a", false);
        set(&mut p, &mut e, "a", |f| f.fade = 20);
        look(&p, 1);
        assert_eq!(of(&p, &[0]).laser, Some([0x33, 0x88, 0xff]));
        // Zeichen-Ebenen: nur in der Anzeige „in den Farben der Ebenen“
        let l = |id: &str, c: &str| drawlayers::Layer { color: c.into(), ..drawlayers::Layer::new(id.into(), id.into()) };
        e.set_layers(&mut p, &[l("x", "#8a63f2"), l("y", "#1fae7a")]);
        look(&p, 1);
        assert_eq!(of(&p, &[0]).drawing, None);
        drawlayers::set_view(&mut p, "color");
        look(&p, 1);
        assert_eq!(of(&p, &[0, 1]), Frame { laser: None, drawing: Some([0x8a, 0x63, 0xf2]) });
        e.sel = [1].into();
        e.to_layer(&mut p, "y");
        look(&p, 1);
        assert_eq!(of(&p, &[0, 1]), Frame::default());
    }

    #[test]
    fn every_colour_can_be_seen_as_a_thin_line() {
        let y = |c: Color32| (0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b())) / 255.0;
        for c in [[0, 0, 0], [0, 0, 255], [255, 224, 0], [255, 255, 255], [0x34, 0xd1, 0x7b], [0xff, 0x40, 0x40], [128, 128, 128]] {
            assert!(y(readable(c, false)) >= 0.375 && y(readable(c, true)) <= 0.505, "{c:?}");
        }
        // was schon gut zu sehen ist, bleibt genau die Farbe der Ebene
        assert_eq!(readable([0xff, 0x40, 0x40], false), Color32::from_rgb(0xff, 0x40, 0x40));
    }
}
