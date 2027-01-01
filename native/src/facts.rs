//! WAS DIE OBERFLÄCHE BEI JEDEM BILD WISSEN WILL, sich aber nur mit der Zeichnung oder der Auswahl ändert: Wo sind Bilder,
//! Maße, Bedingungen? Wie viele Formen liegen auf einem Bett? Ein Durchgang über alle Formen, dann gemerkt, bis sich etwas
//! ändert (`Beds::rev`, `SelKey`). Bei einer DXF mit 50.000 einzelnen Linien wäre das sonst die meiste Arbeit eines Bildes.
use crate::edit::{Editor, SelKey};
use crate::many;
use crate::project::{on_back, Project};
use crate::shapes::{self, truthy, Bounds};
use serde_json::Value;
use std::cell::{OnceCell, RefCell};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Stellen in der Formen-Liste des aktiven Bettes, in ihrer Reihenfolge
#[derive(Debug, Default, PartialEq)]
pub struct Facts {
    /// Bilder (picture::is_image)
    pub images: Vec<usize>,
    /// Formen mit Maßen (measure.rs)
    pub measured: Vec<usize>,
    /// Formen mit Bedingungen der Skizze (contool.rs)
    pub tied: Vec<usize>,
    /// Sperrzonen (project::is_keep_out)
    pub zones: Vec<usize>,
    /// Formen auf Zeichen-Ebenen, die nicht gemacht werden (drawlayers::left_out)
    pub left_out: usize,
    /// Fräs-Bett: so viele Formen in Schritt 1 und 2 (laserstep::counts)
    pub steps: (usize, usize),
    /// Formen auf der Vorderseite, je Bett
    pub front: Vec<usize>,
    /// irgendwo liegt eine verknüpfte Kopie (linkedcopies.rs)
    pub linked: bool,
    /// Rahmen aller Formen des aktiven Bettes, erst ausgerechnet, wenn jemand fragt (`near`)
    boxes: OnceCell<Vec<(usize, Bounds)>>,
}

impl Facts {
    fn read(p: &Project) -> Self {
        let mut f = many::parts(p.shapes(), Facts::part).into_iter().reduce(Facts::and).unwrap_or_default();
        for b in p.beds.iter() {
            let n = many::parts(b, |_, l| (l.iter().filter(|s| !on_back(s)).count(), l.iter().any(|s| truthy(s.get("link")))));
            f.front.push(n.iter().map(|x| x.0).sum());
            f.linked |= n.iter().any(|x| x.1);
        }
        f
    }
    /// ein Stück des aktiven Bettes, das bei `at` anfängt
    fn part(at: usize, list: &[Value]) -> Self {
        let with = |f: &dyn Fn(&Value) -> bool| list.iter().enumerate().filter(|(_, s)| f(s)).map(|(i, _)| at + i).collect::<Vec<_>>();
        let some = |s: &Value, k: &str| s.get(k).and_then(Value::as_array).is_some_and(|a| !a.is_empty());
        Facts {
            images: with(&crate::picture::is_image),
            measured: with(&|s| ["lineDims", "cons", "dims"].iter().any(|k| some(s, k))),
            tied: with(&|s| some(s, "gcons")),
            zones: with(&crate::project::is_keep_out),
            left_out: crate::drawlayers::left_out(list),
            steps: crate::laserstep::counts(list),
            ..Facts::default()
        }
    }
    fn and(mut self, next: Facts) -> Self {
        self.images.extend(next.images);
        self.measured.extend(next.measured);
        self.tied.extend(next.tied);
        self.zones.extend(next.zones);
        self.left_out += next.left_out;
        self.steps = (self.steps.0 + next.steps.0, self.steps.1 + next.steps.1);
        self
    }
}

thread_local! {
    static FACTS: RefCell<Option<((u64, usize), Rc<Facts>)>> = const { RefCell::new(None) };
    static OWNER: RefCell<Option<(SelKey, Option<(usize, bool)>)>> = const { RefCell::new(None) };
    static KINDS: RefCell<Option<(SelKey, Rc<Vec<(usize, usize)>>)>> = const { RefCell::new(None) };
}

pub fn of(p: &Project) -> Rc<Facts> {
    let key = (p.beds.rev(), p.active);
    if let Some(f) = FACTS.with_borrow(|m| m.as_ref().filter(|m| m.0 == key).map(|m| m.1.clone())) {
        return f;
    }
    let f = Rc::new(Facts::read(p));
    FACTS.set(Some((key, f.clone())));
    f
}

/// Formen, deren Rahmen höchstens `r` von dieser Stelle weg ist (Welt-Pixel), in der Reihenfolge der Liste. So fragt jede
/// Bewegung der Maus nur die paar Formen unter ihr genauer
pub fn near(p: &Project, x: f64, y: f64, r: f64) -> Vec<usize> {
    let f = of(p);
    let boxes = f.boxes.get_or_init(|| {
        let part = |at: usize, l: &[Value]| l.iter().enumerate().filter_map(|(i, s)| Some((at + i, shapes::shape_bounds(s)?))).collect::<Vec<_>>();
        many::parts(p.shapes(), part).concat()
    });
    boxes.iter().filter(|(_, b)| !(x < b.min_x - r || x > b.max_x + r || y < b.min_y - r || y > b.max_y + r)).map(|(i, _)| *i).collect()
}

/// Die Form mit den Maß-Formeln der Auswahl (livevars::owner)
pub fn owner(ed: &Editor, p: &Project) -> Option<(usize, bool)> {
    if let Some(o) = OWNER.with_borrow(|m| m.as_ref().filter(|m| ed.is_key(p, &m.0)).map(|m| m.1)) {
        return o;
    }
    let o = crate::livevars::owner(p.shapes(), &ed.sel);
    OWNER.set(Some((ed.key(p), o)));
    o
}

/// Wo eine Form liegt, wie groß sie ist und woher sie kommt: dafür gibt es keine Felder, die man für mehrere Formen
/// zugleich einstellt
const PLACE: [&str; 23] = ["id", "x", "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "w", "h", "width", "height", "points", "bez", "groupId", "name", "gen", "source", "link"];

/// Gleich heißt: alle Werte außer Lage und Größe stimmen überein. Von den Punkten zählt nur, ob es genug für eine Linie sind
fn kind(s: &Value) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (k, v) in s.as_object().into_iter().flatten() {
        if k == "points" {
            v.as_array().map_or(0, Vec::len).min(3).hash(&mut h);
        } else if !PLACE.contains(&k.as_str()) {
            (k, v).hash(&mut h);
        }
    }
    h.finish()
}

/// Die Auswahl für die Felder rechts: von Formen mit gleichen Werten nur die erste, dazu wie viele es davon gibt. Die erste
/// Form der Auswahl steht auch hier vorn
pub fn kinds(ed: &Editor, p: &Project) -> Rc<Vec<(usize, usize)>> {
    if let Some(k) = KINDS.with_borrow(|m| m.as_ref().filter(|m| ed.is_key(p, &m.0)).map(|m| m.1.clone())) {
        return k;
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut known = std::collections::HashMap::new();
    let sel: Vec<(usize, &Value)> = ed.sel.iter().filter_map(|&i| Some((i, p.shapes().get(i)?))).collect();
    for (i, k) in many::parts(&sel, |_, l| l.iter().map(|(i, s)| (*i, kind(s))).collect::<Vec<_>>()).into_iter().flatten() {
        let at = *known.entry(k).or_insert_with(|| {
            out.push((i, 0));
            out.len() - 1
        });
        out[at].1 += 1;
    }
    let k = Rc::new(out);
    KINDS.set(Some((ed.key(p), k.clone())));
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        let text = r#"{"format":"cnc-craft-project","version":1,"bed":{"w":300,"h":200},"activeBed":1,"beds":[{"n":2},{"n":6}],"shapes":[
            {"id":"a","type":"rect"},{"id":"b","type":"rect","side":"back"},
            {"id":"c","type":"line","x1":0,"millingMode":"on-line"},
            {"id":"d","type":"line","x1":5,"millingMode":"on-line","dims":[{"axis":"x","pos":1}]},
            {"id":"e","type":"image","img":{"src":"x"}},
            {"id":"f","type":"line","x1":9,"millingMode":"on-line","gcons":[{"k":"par"}],"noMill":true,"dlOff":true},
            {"id":"g","type":"line","x1":7,"millingMode":"on-line"},
            {"id":"h","type":"line","x1":8,"millingMode":"on-line","laserPart":true,"link":{"of":"a"}}]}"#;
        Project::parse(text).ok().unwrap()
    }

    #[test]
    fn facts_follow_the_drawing() {
        let mut p = project();
        let f = of(&p);
        assert_eq!((&f.images[..], &f.measured[..], &f.tied[..]), (&[2][..], &[1][..], &[3][..]));
        assert_eq!((f.left_out, f.steps, &f.front[..], f.linked), (0, (4, 1), &[1, 6][..], true));
        assert!(Rc::ptr_eq(&f, &of(&p)), "nichts geändert: nicht noch einmal gerechnet");
        // jede Änderung und jeder Bettwechsel zählt
        p.shapes_mut()[0]["lineDims"] = serde_json::json!([{ "i": 0, "j": 1 }]);
        assert_eq!(of(&p).measured, [0, 1]);
        p.active = 0;
        assert_eq!((of(&p).measured.len(), of(&p).steps), (0, (1, 0)));
    }

    #[test]
    fn same_values_count_once() {
        let mut p = project();
        let mut ed = Editor::new(1);
        ed.sel.extend([0, 1, 4, 5]);
        // Lage und Kennung zählen nicht, Maße und der Laser-Haken schon
        assert_eq!(*kinds(&ed, &p), [(0, 2), (1, 1), (5, 1)]);
        p.shapes_mut()[4]["millingDepth"] = (-3).into();
        assert_eq!(*kinds(&ed, &p), [(0, 1), (1, 1), (4, 1), (5, 1)]);
        ed.sel.remove(&0);
        assert_eq!(*kinds(&ed, &p), [(1, 1), (4, 1), (5, 1)]);
        // Stellen, die es nicht gibt
        ed.sel.insert(99);
        assert_eq!(kinds(&ed, &p).len(), 3);
    }

    #[test]
    fn near_finds_what_every_shape_would_answer() {
        let shapes: Vec<String> = (0..300)
            .map(|i| {
                let (x, y) = ((i * 37 % 290) as f64, (i * 53 % 190) as f64);
                match i % 3 {
                    0 => format!(r#"{{"id":"s{i}","type":"circle","x":{x},"y":{y},"w":{},"h":9}}"#, 3 + i % 11),
                    1 => format!(r#"{{"id":"s{i}","type":"line","x":{x},"y":{y},"w":{},"h":-7}}"#, i % 23 - 11),
                    _ => format!(r#"{{"id":"s{i}","type":"rect","x":{x},"y":{y},"w":{},"h":12}}"#, 4 + i % 17),
                }
            })
            .collect();
        let mut p = Project::parse(&format!(r#"{{"format":"cnc-craft-project","version":1,"bed":{{"w":300,"h":200}},"shapes":[{}]}}"#, shapes.join(","))).ok().unwrap();
        for round in 0..2 {
            for k in 0..200 {
                let (x, y, r) = ((k * 31 % 320) as f64 - 10.0, (k * 17 % 220) as f64 - 10.0, (k % 7) as f64);
                let all: Vec<usize> = (0..p.shapes().len())
                    .filter(|&i| {
                        let b = shapes::shape_bounds(&p.shapes()[i]).unwrap();
                        x >= b.min_x - r && x <= b.max_x + r && y >= b.min_y - r && y <= b.max_y + r
                    })
                    .collect();
                assert_eq!(near(&p, x, y, r), all, "{round} {k}");
                // die nächste Linie in Reichweite, bei gleichem Abstand die obere
                let mut best: Option<(usize, f64)> = None;
                for i in 0..p.shapes().len() {
                    let d = shapes::distance_to_shape(x, y, &p.shapes()[i]);
                    if all.contains(&i) && d <= best.map_or(r, |b| b.1) {
                        best = Some((i, d));
                    }
                }
                assert_eq!(crate::edit::hit(&p, x, y, r), best.map(|b| b.0));
            }
            // geändert: die neuen Rahmen zählen
            p.shapes_mut().iter_mut().for_each(|s| s["x"] = serde_json::json!(s["x"].as_f64().unwrap() / 2.0));
        }
    }
}
