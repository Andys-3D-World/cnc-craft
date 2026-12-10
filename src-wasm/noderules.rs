//! KNOTEN-EDITOR: Regeln des Graphen – Leitungen setzen (Typ passt, kein Kreis, je Eingang nur eine), Knoten anhängen,
//! Reihenfolge beim Rechnen, fehlende Eingänge, gespeicherte Graphen prüfen. Alles reine Rechnungen auf einem mageren
//! Graphen (`nodes: [{id, type}]`, `links`); den lebenden Graphen mit den Einstellungen hält das Fenster (src/nodes/graph.ts).

use crate::nodedefs::{self, Def};
use crate::twosided::js_to_number;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// längster Text in einer Text-Einstellung (auch aus fremden Dateien), gezählt wie in JavaScript
const MAX_TEXT: usize = 400;

#[derive(Deserialize, Clone)]
pub struct Node {
    id: String,
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize, Serialize, Clone)]
pub struct Link {
    from: String,
    out: String,
    to: String,
    inp: String,
}
#[derive(Deserialize, Clone, Default)]
pub struct Graph {
    nodes: Vec<Node>,
    links: Vec<Link>,
}

/// Wert als Art wie `typeof` in JavaScript
fn type_of(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "string",
        Value::Number(_) => "number",
        Value::Bool(_) => "boolean",
        _ => "object",
    }
}

impl Graph {
    fn def(&self, id: &str) -> Option<&'static Def> {
        self.nodes
            .iter()
            .find(|n| n.id == id)
            .and_then(|n| nodedefs::find(&n.kind))
    }
    fn in_type(&self, id: &str, port: &str) -> Option<&'static str> {
        self.def(id)?
            .all_inputs()
            .into_iter()
            .find(|(n, _)| *n == port)
            .map(|(_, k)| k)
    }
    fn out_type(&self, id: &str, port: &str) -> Option<&'static str> {
        self.def(id)?
            .outputs
            .iter()
            .find(|p| p.name == port)
            .map(|p| p.kind)
    }
    fn taken(&self, id: &str, inp: &str) -> bool {
        self.links.iter().any(|l| l.to == id && l.inp == inp)
    }
    /// Alle Knoten, die (über Leitungen) hinter diesem hängen – der Knoten selbst zählt mit
    fn downstream(&self, id: &str) -> Vec<String> {
        let (mut seen, mut stack): (Vec<String>, Vec<&str>) = (vec![], vec![id]);
        while let Some(x) = stack.pop() {
            if seen.iter().any(|s| s == x) {
                continue;
            }
            seen.push(x.to_string());
            stack.extend(
                self.links
                    .iter()
                    .filter(|l| l.from == x)
                    .map(|l| l.to.as_str()),
            );
        }
        seen
    }
    /// Würde die Leitung from → to einen Kreis schließen? (von to aus kommt man schon zu from)
    fn cycle(&self, from: &str, to: &str) -> bool {
        self.downstream(to).iter().any(|x| x == from)
    }
    /// Leitung setzen (ersetzt eine alte am selben Eingang). false = Typ passt nicht oder Kreis
    fn connect(&mut self, from: &str, out: &str, to: &str, inp: &str) -> bool {
        let a = self.out_type(from, out);
        if a.is_none() || a != self.in_type(to, inp) || self.cycle(from, to) {
            return false;
        }
        self.links.retain(|l| !(l.to == to && l.inp == inp));
        self.links.push(Link {
            from: from.into(),
            out: out.into(),
            to: to.into(),
            inp: inp.into(),
        });
        true
    }
    /// Erster freier Eingang von `to`, der zum Ausgang passt (sonst der erste passende, auch wenn er belegt ist)
    fn fitting(&self, from: &str, out: &str, to: &str) -> Option<&'static str> {
        let ty = self.out_type(from, out)?;
        let d = self.def(to)?;
        if self.cycle(from, to) {
            return None;
        }
        let fits: Vec<&'static str> = d
            .all_inputs()
            .into_iter()
            .filter(|(_, k)| *k == ty)
            .map(|(n, _)| n)
            .collect();
        fits.iter()
            .find(|n| !self.taken(to, n))
            .or(fits.first())
            .copied()
    }
    /// Neuen Knoten hinter einen vorhandenen hängen: der erste Ausgang von `after`, zu dem der neue einen Eingang hat, wird
    /// verbunden. Ging dieser Ausgang bisher an genau einen Knoten und gibt der neue denselben Typ wieder aus, kommt der
    /// neue dazwischen. None = passt nicht, sonst der Knoten, der jetzt hinter dem neuen hängt (oder keiner).
    fn attach_after(&mut self, after: &str, node: &Node) -> Option<Option<String>> {
        let (da, dn) = (self.def(after)?, nodedefs::find(&node.kind)?);
        if after == node.id {
            return None;
        }
        for o in &da.outputs {
            // feste Eingänge zuerst – Zahlen-Eingänge der Einstellungen nur, wenn sonst nichts passt
            let Some((inp, _)) = dn.all_inputs().into_iter().find(|(_, k)| *k == o.kind) else {
                continue;
            };
            let old: Vec<Link> = self
                .links
                .iter()
                .filter(|l| l.from == after && l.out == o.name)
                .cloned()
                .collect();
            if !self.connect(after, o.name, &node.id, inp) {
                continue;
            }
            if let (1, Some(back)) = (old.len(), dn.outputs.iter().find(|p| p.kind == o.kind)) {
                // connect ersetzt die alte Leitung am selben Eingang
                if self.connect(&node.id, back.name, &old[0].to, &old[0].inp) {
                    return Some(Some(old[0].to.clone()));
                }
            }
            return Some(None);
        }
        None
    }
    /// Neuen Knoten vor einen vorhandenen hängen: sein erster Ausgang geht an einen noch freien, passenden Eingang
    fn attach_before(&mut self, before: &str, node: &Node) -> bool {
        let (Some(db), Some(dn)) = (self.def(before), nodedefs::find(&node.kind)) else {
            return false;
        };
        if before == node.id {
            return false;
        }
        dn.outputs.iter().any(|o| {
            let free = db
                .inputs
                .iter()
                .find(|p| p.kind == o.kind && !self.taken(before, p.name));
            free.is_some_and(|p| self.connect(&node.id, o.name, before, p.name))
        })
    }
    /// Eingänge, an denen noch eine Leitung fehlt: alle mit `need`, und der erste feste Eingang, wenn an keinem festen etwas hängt
    fn missing(&self, node: &Node) -> Vec<&'static str> {
        let Some(d) = nodedefs::find(&node.kind) else {
            return vec![];
        };
        let need: Vec<&'static str> = d
            .inputs
            .iter()
            .filter(|p| p.need && !self.taken(&node.id, p.name))
            .map(|p| p.name)
            .collect();
        if need.is_empty() && !d.inputs.iter().any(|p| self.taken(&node.id, p.name)) {
            return d.inputs.first().map(|p| p.name).into_iter().collect();
        }
        need
    }
    /// Reihenfolge: jeder Knoten nach allen, von denen er abhängt (Nummern)
    fn order(&self) -> Vec<usize> {
        fn visit(
            g: &Graph,
            id: &str,
            path: &mut Vec<String>,
            done: &mut Vec<String>,
            out: &mut Vec<usize>,
        ) {
            if done.iter().any(|x| x == id) || path.iter().any(|x| x == id) {
                return;
            }
            path.push(id.into());
            for l in g.links.iter().filter(|l| l.to == id) {
                visit(g, &l.from, path, done, out);
            }
            path.pop();
            done.push(id.into());
            out.extend(g.nodes.iter().rposition(|n| n.id == id));
        }
        let (mut done, mut out) = (vec![], vec![]);
        for n in &self.nodes {
            visit(self, &n.id, &mut vec![], &mut done, &mut out);
        }
        out
    }
    /// Rechenplan: je Knoten seine Eingänge mit der Leitung daran, und welche davon eine Einstellung ersetzen (`ports`)
    fn plan(&self) -> Value {
        let step = |k: usize| {
            let n = &self.nodes[k];
            let d = nodedefs::find(&n.kind);
            let inputs: Vec<Value> = d
                .map(|d| d.all_inputs())
                .unwrap_or_default()
                .into_iter()
                .map(|(name, kind)| {
                    match self.links.iter().find(|l| l.to == n.id && l.inp == name) {
                        Some(l) => {
                            json!({ "name": name, "type": kind, "from": l.from, "out": l.out })
                        }
                        None => json!({ "name": name, "type": kind }),
                    }
                })
                .collect();
            let ports: Vec<&str> = d
                .map(|d| d.params.iter().filter(|p| p.port).map(|p| p.key).collect())
                .unwrap_or_default();
            json!({ "node": k, "inputs": inputs, "ports": ports })
        };
        json!(self.order().into_iter().map(step).collect::<Vec<_>>())
    }
}

/// Text auf höchstens `n` Zeichen kürzen (gezählt wie in JavaScript; ein halbes Zeichen am Ende fällt weg)
fn cut(s: &str, n: usize) -> String {
    let mut left = n;
    s.chars()
        .take_while(|c| {
            let ok = c.len_utf16() <= left;
            left = if ok { left - c.len_utf16() } else { 0 };
            ok
        })
        .collect()
}

/// Einstellungen eines Knotens aus einer Datei: nur bekannte, mit der richtigen Art – sonst der Standard
fn clean_params(d: &Def, raw: Option<&Value>) -> Map<String, Value> {
    let raw = raw.and_then(|v| v.as_object());
    let mut out = Map::new();
    for p in d.params.iter().filter(|p| p.kind != "button") {
        let v = raw.and_then(|o| o.get(p.key));
        let good = match (p.kind, v) {
            ("number", Some(Value::Null)) => None,
            ("number", Some(Value::String(s))) if s.is_empty() => None,
            ("number", v) => Some(js_to_number(v))
                .filter(|x| x.is_finite())
                .map(|x| json!(x)),
            ("check", v) => v.filter(|v| v.is_boolean()).cloned(),
            ("text", v) => v.and_then(|v| v.as_str()).map(|s| json!(cut(s, MAX_TEXT))),
            (_, v) => v.filter(|v| type_of(v) == type_of(&p.def)).cloned(),
        };
        out.insert(p.key.into(), good.unwrap_or_else(|| p.def.clone()));
    }
    out
}

/// Gespeicherten Graphen prüfen: unbekannte Knoten und kaputte Leitungen fallen weg
fn sanitize(x: &Value) -> Value {
    let list = |k: &str| {
        x.as_object()
            .and_then(|o| o.get(k))
            .and_then(|v| v.as_array())
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    };
    let id_ok = |s: &str| {
        (1..=40).contains(&s.len())
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    };
    let mut g = Graph::default();
    let mut nodes: Vec<Value> = vec![];
    for n in list("nodes") {
        let text = |k: &str| n.get(k).and_then(|v| v.as_str());
        let (Some(id), Some(d)) = (text("id"), text("type").and_then(nodedefs::find)) else {
            continue;
        };
        if !id_ok(id) || g.nodes.iter().any(|q| q.id == id) {
            continue;
        }
        let at = |k: &str| {
            Some(js_to_number(n.get(k)))
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
        };
        nodes.push(json!({ "id": id, "type": d.kind, "x": at("x"), "y": at("y"), "params": clean_params(d, n.get("params")) }));
        g.nodes.push(Node {
            id: id.into(),
            kind: d.kind.into(),
        });
    }
    for l in list("links")
        .iter()
        .filter(|l| l.is_object())
        .filter_map(|l| Link::deserialize(l).ok())
    {
        g.connect(&l.from, &l.out, &l.to, &l.inp);
    }
    json!({ "nodes": nodes, "links": g.links })
}

/// Mitgelieferte Vorlage als Graph (`ids`: Kennungen für die Knoten, vom Fenster)
fn recipe(id: &str, ids: &[String]) -> Option<Value> {
    let r = nodedefs::recipes().iter().find(|r| r.id == id)?;
    let ids = ids.get(..r.steps.len())?;
    let nodes: Vec<Value> = r.steps.iter().zip(ids).map(|((kind, x, y, params), id)| json!({ "id": id, "type": kind, "x": x, "y": y, "params": params })).collect();
    let links: Vec<Value> = r
        .wires
        .iter()
        .map(|(a, out, b, inp)| json!({ "from": ids[*a], "out": out, "to": ids[*b], "inp": inp }))
        .collect();
    Some(sanitize(&json!({ "nodes": nodes, "links": links })))
}

/// Befehl "node_rules": `{ op, g, … }`. Antworten, die Leitungen ändern: `{ ok, links }` (bei after dazu `moved`)
pub fn run(a: &Value) -> Result<Value, String> {
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let op = s("op");
    match op {
        "sanitize" => return Ok(sanitize(&a["x"])),
        "recipe" => {
            let ids: Vec<String> = Vec::deserialize(&a["ids"]).map_err(|e| e.to_string())?;
            return recipe(s("id"), &ids).ok_or_else(|| "recipe".into());
        }
        _ => {}
    }
    let mut g = Graph::deserialize(&a["g"]).map_err(|e| format!("g: {e}"))?;
    let node = || Node::deserialize(&a["node"]).map_err(|e| format!("node: {e}"));
    Ok(match op {
        "connect" => {
            let ok = g.connect(s("from"), s("out"), s("to"), s("inp"));
            json!({ "ok": ok, "links": g.links })
        }
        "after" => {
            let moved = g.attach_after(s("id"), &node()?);
            json!({ "ok": moved.is_some(), "moved": moved.flatten(), "links": g.links })
        }
        "before" => {
            let ok = g.attach_before(s("id"), &node()?);
            json!({ "ok": ok, "links": g.links })
        }
        "fitting" => json!({ "inp": g.fitting(s("from"), s("out"), s("to")) }),
        "cycle" => json!(g.cycle(s("from"), s("to"))),
        "downstream" => json!(g.downstream(s("id"))),
        "missing" => json!(g.missing(&node()?)),
        "plan" => g.plan(),
        _ => return Err("node_rules: op".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recipe_is_complete() {
        let ids: Vec<String> = (0..12).map(|k| format!("n{k}")).collect();
        for r in nodedefs::recipes() {
            let g = recipe(r.id, &ids).unwrap();
            assert_eq!(
                g["nodes"].as_array().unwrap().len(),
                r.steps.len(),
                "{}",
                r.id
            );
            assert_eq!(
                g["links"].as_array().unwrap().len(),
                r.wires.len(),
                "{}",
                r.id
            );
            // jede Einstellung der Vorlage gibt es am Knoten, und sie bleibt, wie sie ist
            for (n, (_, _, _, params)) in g["nodes"].as_array().unwrap().iter().zip(&r.steps) {
                for (k, v) in params.as_object().unwrap() {
                    let same = match (v.as_f64(), n["params"][k].as_f64()) {
                        (Some(a), Some(b)) => a == b,
                        _ => n["params"][k] == *v,
                    };
                    assert!(same, "{} {k}", r.id);
                }
            }
        }
    }

    #[test]
    fn table_is_sane() {
        let mut seen: Vec<&str> = vec![];
        for d in nodedefs::table() {
            assert!(!seen.contains(&d.kind), "{} twice", d.kind);
            seen.push(d.kind);
            for (k, (name, _)) in d.all_inputs().iter().enumerate() {
                assert!(
                    !d.all_inputs()[..k].iter().any(|(n, _)| n == name),
                    "{}: input {name} twice",
                    d.kind
                );
            }
        }
        // gerechnet wird jeder in nodegraph.rs, bis auf Verschachteln (Fenster)
        for k in seen {
            assert!(
                k == "nest" || crate::nodegraph::RUST_NODES.contains(&k),
                "{k}"
            );
        }
        assert_eq!(nodedefs::table().last().unwrap().kind, "output");
    }

    #[test]
    fn long_text_is_cut_like_in_javascript() {
        assert_eq!(cut("abcdef", 4), "abcd");
        assert_eq!(cut("ab\u{1F600}cd", 4), "ab\u{1F600}");
        assert_eq!(cut("abc\u{1F600}d", 4), "abc");
        assert_eq!(cut("äöü", 400), "äöü");
    }

    #[test]
    fn a_loop_from_a_foreign_file_does_not_hang() {
        let n = |id: &str| json!({ "id": id, "type": "transform" });
        let l = |a: &str, b: &str| json!({ "from": a, "out": "shapes", "to": b, "inp": "shapes" });
        let g = json!({ "nodes": [n("a"), n("b")], "links": [l("a", "b"), l("b", "a")] });
        let plan = run(&json!({ "op": "plan", "g": g })).unwrap();
        assert_eq!(plan.as_array().unwrap().len(), 2);
        let clean = run(&json!({ "op": "sanitize", "x": g })).unwrap();
        assert_eq!(clean["links"], json!([l("a", "b")]));
    }
}
