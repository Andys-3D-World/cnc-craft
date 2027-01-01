//! SPEICHER DES VERLAUFS: wie ein Schritt zum Rückgängigmachen die Formen vorher und nachher merkt (edit.rs).
//! Ohne das läge bei jedem Schritt zweimal die ganze Zeichnung im Speicher – bei feinen Umrissen oder Bildern schnell
//! viele Gigabyte. Hier gilt:
//!  - eine Form, die ein Schritt nicht ändert, teilt er sich mit den Schritten davor (`keep` mit dem letzten Stand),
//!  - Punktlisten liegen dicht: 32 Byte je Punkt statt über 300. Zahlen bleiben genau so, wie sie waren (5 und 5.0),
//!  - `Kept::size` sagt ungefähr, wie viel neu dazukam; edit.rs lässt damit die ältesten Schritte fallen.
use serde_json::{Map, Number, Value};
use std::collections::HashMap;
use std::sync::Arc;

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
        let mut ids: Option<HashMap<&str, &Arc<Pack>>> = None;
        let mut fresh = 0;
        let list = shapes
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if let Some(a) = old.get(i).filter(|a| a.is(s)) {
                    return a.clone();
                }
                let ids = ids.get_or_insert_with(|| old.iter().filter_map(|a| Some((id_of(a)?, a))).collect());
                if let Some(a) = s.get("id").and_then(Value::as_str).and_then(|id| ids.get(id)).filter(|a| a.is(s)) {
                    return (*a).clone();
                }
                let p = Pack::of(s);
                fresh += 64 + p.size();
                Arc::new(p)
            })
            .collect::<Vec<_>>();
        fresh += 8 * list.len();
        Kept { list, fresh }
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
