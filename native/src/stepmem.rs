//! SPEICHER DES VERLAUFS: wie ein Schritt zum Rückgängigmachen die Formen vorher und nachher merkt (edit.rs).
//! Ohne das läge bei jedem Schritt zweimal die ganze Zeichnung im Speicher – bei feinen Umrissen oder Bildern schnell
//! viele Gigabyte. Hier gilt:
//!  - eine Form, die ein Schritt nicht ändert, teilt er sich mit den Schritten davor (`keep` mit dem letzten Stand),
//!  - Punktlisten liegen dicht: 32 Byte je Punkt statt über 300. Zahlen bleiben genau so, wie sie waren (5 und 5.0),
//!  - `Kept::size` sagt ungefähr, wie viel neu dazukam; edit.rs lässt damit die ältesten Schritte fallen.
use crate::many;
use serde_json::{Map, Number, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Ein Wert, Punktlisten dicht gepackt
#[derive(Debug, PartialEq)]
enum Pack {
    Plain(Value),
    /// nur Punkte { "x": …, "y": … } in dieser Reihenfolge
    Points(Box<[[Number; 2]]>),
    List(Vec<Pack>),
    Fields(Vec<(Box<str>, Pack)>),
}

/// ab so vielen Punkten lohnt es sich
const MIN: usize = 4;

fn xy(v: &Value) -> Option<[&Number; 2]> {
    let o = v.as_object().filter(|o| o.len() == 2)?;
    let mut it = o.iter();
    match (it.next()?, it.next()?) {
        ((a, Value::Number(x)), (b, Value::Number(y))) if a == "x" && b == "y" => Some([x, y]),
        _ => None,
    }
}
fn all_points(a: &[Value]) -> bool {
    a.len() >= MIN && a.iter().all(|q| xy(q).is_some())
}
/// steckt irgendwo eine Punktliste drin?
fn has_points(v: &Value) -> bool {
    match v {
        Value::Array(a) => all_points(a) || a.iter().any(has_points),
        Value::Object(o) => o.values().any(has_points),
        _ => false,
    }
}

impl Pack {
    fn of(v: &Value) -> Pack {
        match v {
            Value::Array(a) if all_points(a) => Pack::Points(a.iter().filter_map(xy).map(|[x, y]| [x.clone(), y.clone()]).collect()),
            _ if !has_points(v) => Pack::Plain(v.clone()),
            Value::Array(a) => Pack::List(a.iter().map(Pack::of).collect()),
            Value::Object(o) => Pack::Fields(o.iter().map(|(k, v)| (k.as_str().into(), Pack::of(v))).collect()),
            _ => Pack::Plain(v.clone()),
        }
    }
    fn open(&self) -> Value {
        match self {
            Pack::Plain(v) => v.clone(),
            Pack::Points(p) => Value::Array(
                p.iter()
                    .map(|[x, y]| {
                        let mut o = Map::with_capacity(2);
                        o.insert("x".into(), Value::Number(x.clone()));
                        o.insert("y".into(), Value::Number(y.clone()));
                        Value::Object(o)
                    })
                    .collect(),
            ),
            Pack::List(l) => Value::Array(l.iter().map(Pack::open).collect()),
            Pack::Fields(f) => Value::Object(f.iter().map(|(k, v)| (k.to_string(), v.open())).collect()),
        }
    }
    /// genau derselbe Wert, auch die Reihenfolge der Felder (sie steht so in der Datei)
    fn is(&self, v: &Value) -> bool {
        match (self, v) {
            (Pack::Plain(a), v) => same(a, v),
            (Pack::Points(p), Value::Array(a)) => p.len() == a.len() && p.iter().zip(a).all(|(p, q)| xy(q).is_some_and(|[x, y]| *x == p[0] && *y == p[1])),
            (Pack::List(l), Value::Array(a)) => l.len() == a.len() && l.iter().zip(a).all(|(p, v)| p.is(v)),
            (Pack::Fields(f), Value::Object(o)) => f.len() == o.len() && f.iter().zip(o).all(|((k, p), (l, v))| **k == **l && p.is(v)),
            _ => false,
        }
    }
    /// ungefähre Größe in Byte
    fn size(&self) -> usize {
        match self {
            Pack::Plain(v) => value_size(v),
            Pack::Points(p) => 32 * p.len(),
            Pack::List(l) => l.iter().map(|p| 72 + p.size()).sum(),
            Pack::Fields(f) => f.iter().map(|(k, p)| 100 + k.len() + p.size()).sum(),
        }
    }
}
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().zip(y).all(|((k, x), (l, y))| k == l && same(x, y)),
        _ => a == b,
    }
}
fn value_size(v: &Value) -> usize {
    match v {
        Value::String(s) => s.len(),
        Value::Array(a) => a.iter().map(|v| 72 + value_size(v)).sum(),
        Value::Object(o) => o.iter().map(|(k, v)| 136 + k.len() + value_size(v)).sum(),
        _ => 0,
    }
}

/// Stellen, an denen sich die Formen geändert haben. None: es sind andere Formen oder sie liegen in anderer Reihenfolge
pub fn changed(a: &[Value], b: &[Value]) -> Option<Vec<usize>> {
    if a.len() != b.len() {
        return None;
    }
    let part = |at: usize, l: &[Value]| {
        let mut out = Vec::new();
        for (i, (x, y)) in l.iter().zip(&b[at..]).enumerate().filter(|(_, (x, y))| !same(x, y)) {
            if x.get("id") != y.get("id") {
                return None;
            }
            // nur andere Reihenfolge der Felder: dieselbe Form
            if x != y {
                out.push(at + i);
            }
        }
        Some(out)
    };
    many::parts(a, part).into_iter().collect::<Option<Vec<_>>>().map(|l| l.concat())
}

/// Formen eines Betts zu einem Zeitpunkt
#[derive(Clone, Debug, Default)]
pub struct Kept {
    list: Vec<Arc<Pack>>,
    /// so viele Byte kamen neu dazu, der Rest gehört schon anderen
    fresh: usize,
}
impl PartialEq for Kept {
    fn eq(&self, o: &Kept) -> bool {
        self.list.len() == o.list.len() && self.list.iter().zip(&o.list).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}

impl Kept {
    /// Formen merken; was in `known` genau so schon liegt, wird geteilt
    pub fn of(shapes: &[Value], known: Option<&Kept>) -> Kept {
        let old = known.map(|k| k.list.as_slice()).unwrap_or_default();
        // dieselbe Stelle passt fast immer; die Suche nach der Kennung nur, wenn sich etwas verschoben hat
        let ids: OnceLock<HashMap<&str, &Arc<Pack>>> = OnceLock::new();
        let parts = many::parts(shapes, |at, part| {
            let mut fresh = 0;
            let list: Vec<Arc<Pack>> = part
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    if let Some(a) = old.get(at + i).filter(|a| a.is(s)) {
                        return a.clone();
                    }
                    let ids = ids.get_or_init(|| old.iter().filter_map(|a| Some((id_of(a)?, a))).collect());
                    if let Some(a) = s.get("id").and_then(Value::as_str).and_then(|id| ids.get(id)).filter(|a| a.is(s)) {
                        return (*a).clone();
                    }
                    let p = Pack::of(s);
                    fresh += 64 + p.size();
                    Arc::new(p)
                })
                .collect();
            (list, fresh)
        });
        let fresh = parts.iter().map(|p| p.1).sum::<usize>() + 8 * shapes.len();
        Kept { list: parts.into_iter().flat_map(|p| p.0).collect(), fresh }
    }

    /// genau diese Formen?
    pub fn is(&self, shapes: &[Value]) -> bool {
        self.list.len() == shapes.len() && self.list.iter().zip(shapes).all(|(a, s)| a.is(s))
    }

    /// die Formen wieder herstellen; was in `now` an derselben Stelle schon stimmt, bleibt einfach liegen
    pub fn put_back(&self, now: &mut Vec<Value>) {
        now.truncate(self.list.len());
        for (i, a) in self.list.iter().enumerate() {
            match now.get_mut(i) {
                Some(s) if a.is(s) => {}
                Some(s) => *s = a.open(),
                None => now.push(a.open()),
            }
        }
    }
    pub fn open(&self) -> Vec<Value> {
        self.list.iter().map(|a| a.open()).collect()
    }
    pub fn size(&self) -> usize {
        self.fresh
    }
}
fn id_of(p: &Pack) -> Option<&str> {
    match p {
        Pack::Plain(v) => v.get("id")?.as_str(),
        Pack::Fields(f) => match &f.iter().find(|(k, _)| &**k == "id")?.1 {
            Pack::Plain(v) => v.as_str(),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fine(id: &str, n: usize, off: f64) -> Value {
        let pts: Vec<Value> = (0..n).map(|i| json!({ "x": i as f64 + off, "y": 0.1 * i as f64 })).collect();
        json!({ "id": id, "type": "polyline", "points": pts, "closed": true, "x": 0, "y": 0.0 })
    }

    #[test]
    fn every_value_comes_back_exactly_as_it_was() {
        let odd = json!({ "id": "a", "points": [{ "x": 5, "y": 5.0 }, { "x": -0.0, "y": 1e-300 }, { "x": u64::MAX, "y": i64::MIN }, { "x": 0.1, "y": 3 }],
            "textPath": [{ "pts": [{ "x": 1, "y": 2 }, { "x": 3, "y": 4 }, { "x": 5, "y": 6 }, { "x": 7, "y": 8 }], "closed": true }, null],
            "turned": [{ "y": 1, "x": 2 }, { "y": 1, "x": 2 }, { "y": 1, "x": 2 }, { "y": 1, "x": 2 }],
            "arc": [{ "x": 1, "y": 2, "b": 3 }, { "x": 1, "y": 2 }, { "x": 1, "y": 2 }, { "x": 1, "y": 2 }], "none": null, "empty": [], "s": "ü" });
        for v in [odd, fine("b", 50, 0.25), json!([1, "x"]), json!({}), json!(null), json!([{ "x": 1, "y": 2 }])] {
            let p = Pack::of(&v);
            assert_eq!(p.open().to_string(), v.to_string());
            assert!(p.is(&v) && p == Pack::of(&v));
        }
    }

    #[test]
    fn only_changed_shapes_are_looked_at() {
        let was: Vec<Value> = (0..6).map(|i| fine(&format!("s{i}"), 5, i as f64)).collect();
        assert_eq!(changed(&was, &was), Some(vec![]));
        // andere Reihenfolge der Felder ist keine Änderung, eine andere Zahl schon
        let mut now = was.clone();
        let turned: Map<String, Value> = now[1].as_object().unwrap().iter().rev().map(|(k, v)| (k.clone(), v.clone())).collect();
        now[1] = Value::Object(turned);
        now[3]["x"] = json!(4);
        now[5] = fine("s5", 5, 9.0);
        assert_eq!(changed(&was, &now), Some(vec![3, 5]));
        // der Name des Schritts ist derselbe wie mit allen Formen
        let l = changed(&was, &now).unwrap();
        let all = crate::histkind::classify(&was, &now);
        assert_eq!(crate::histkind::classify(l.iter().map(|&i| &was[i]), l.iter().map(|&i| &now[i])), all);
        // andere Formen, andere Reihenfolge, andere Anzahl: alles ansehen
        now.swap(0, 1);
        assert_eq!(changed(&was, &now), None);
        assert_eq!(changed(&was, &was[..5]), None);
        assert_eq!(changed(&[], &[]), Some(vec![]));
    }

    #[test]
    fn a_large_drawing_is_kept_the_same_way() {
        // so viele, dass mehrere Kerne daran arbeiten (many.rs)
        let was: Vec<Value> = (0..12_000).map(|i| json!({ "id": format!("l{i}"), "type": "line", "x": i, "y": 1.5, "w": 3, "h": 4 })).collect();
        let a = Kept::of(&was, None);
        let mut now = was.clone();
        now[7_777]["x"] = json!(1);
        now.remove(20);
        let b = Kept::of(&now, Some(&a));
        assert!(a.is(&was) && b.is(&now));
        assert_eq!((a.list.len(), b.list.len()), (12_000, 11_999));
        // geteilt bis auf die eine geänderte Form
        assert!(Arc::ptr_eq(&a.list[21], &b.list[20]) && Arc::ptr_eq(&a.list[11_999], &b.list[11_998]));
        assert_eq!(b.size() - 8 * now.len(), 64 + Pack::of(&now[7_776]).size());
        assert_eq!(changed(&was, &was), Some(vec![]));
        let mut one = was.clone();
        one[11_111]["y"] = json!(2);
        assert_eq!(changed(&was, &one), Some(vec![11_111]));
    }

    #[test]
    fn other_values_are_noticed() {
        let v = json!({ "id": "a", "points": [{ "x": 1, "y": 2 }, { "x": 3, "y": 4 }, { "x": 5, "y": 6 }, { "x": 7, "y": 8 }], "depth": 2 });
        let p = Pack::of(&v);
        for (at, new) in [("/points/2/x", json!(5.5)), ("/points/2/x", json!(5.0)), ("/points/3", json!({ "x": 7, "y": 8, "b": 1 })), ("/depth", json!(3)), ("/points", json!([]))] {
            let mut w = v.clone();
            *w.pointer_mut(at).unwrap() = new;
            assert!(!p.is(&w), "{at}");
        }
        // andere Reihenfolge der Felder
        assert!(!p.is(&json!({ "points": v["points"], "id": "a", "depth": 2 })));
    }

    #[test]
    fn unchanged_shapes_are_shared_and_dense() {
        let mut all: Vec<Value> = (0..20).map(|i| fine(&format!("s{i}"), 1000, i as f64)).collect();
        let a = Kept::of(&all, None);
        assert!(a.size() > 20 * 32_000 && a.size() < 20 * 40_000, "{}", a.size());
        // eine geändert, eine vorne gelöscht: alle anderen werden geteilt
        all[7] = fine("s7", 1000, 0.5);
        all.remove(0);
        let b = Kept::of(&all, Some(&a));
        assert!(b.size() < 40_000, "{}", b.size());
        assert!(b.is(&all) && !a.is(&all) && a != b && b == Kept::of(&all, None));
        // zurück: aus dem jetzigen Stand und aus dem Nichts dasselbe
        let was = a.open();
        let mut now = all.clone();
        a.put_back(&mut now);
        assert_eq!(now, was);
        b.put_back(&mut now);
        assert_eq!(now, all);
        let mut none = Vec::new();
        b.put_back(&mut none);
        assert_eq!(none, all);
    }
}
