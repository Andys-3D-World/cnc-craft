//! WERKZEUG-GRUPPEN – welche Formen mit welchem Werkzeug gefräst werden, in welcher Reihenfolge (früher orderToolGroups
//! in `src/cam.ts`, für die Übersicht „Werkzeuge im Auftrag“ im Reiter „Fräsen“)
//!
//! Dieselbe Ordnung wie beim G-Code (tool_groups in `millgcode.rs`), hier aber auf den rohen Formen des Fensters:
//!  1. Gewinde zum Schluss (Kern-Loch bzw. Bolzen muss vorher fertig sein)
//!  2. Werkzeuge, die Teile ausschneiden (außen), zuletzt – sonst liegt das Teil schon lose
//!  3. sonst kleineres Werkzeug zuerst, dann Reihenfolge in der Bibliothek
//!  4. Restmaterial: nach dem eigenen Werkzeug ein zweiter Durchgang mit dem kleineren (größeres zuerst); schneidet die
//!     Gruppe auch aus, wird sie geteilt: erst innen, dann Restmaterial, dann ausschneiden

use crate::milljob::{expand_ops, get, jn, js, mode_of, Lib};
use serde_json::{json, Value};
use std::cmp::Ordering;

/// Ein Eintrag einer Gruppe: Form (Nummer in der erweiterten Liste) oder Restmaterial-Durchgang einer Form
#[derive(Clone, Copy, PartialEq)]
enum Item {
    Shape(usize),
    Rest(usize),
}

/// Unterschied wie im Fenster: a − b, nicht endlich (NaN) zählt wie „gleich“ (`||` geht zum nächsten Schlüssel)
fn cmp_num(d: f64) -> Option<Ordering> {
    if d < 0.0 {
        Some(Ordering::Less)
    } else if d > 0.0 {
        Some(Ordering::Greater)
    } else {
        None
    }
}

/// `tool?.diameter ?? 0`: fehlt der Wert (oder null), zählt 0
fn dia(lib: &Lib, t: Option<usize>) -> f64 {
    match t.and_then(|i| get(lib.t(i), "diameter")) {
        None | Some(Value::Null) => 0.0,
        v => jn(v),
    }
}

/// `lib.indexOf(tool)`: Platz in getTools(), −1 für keines oder das gewählte außerhalb der Liste
fn lib_index(lib: &Lib, t: Option<usize>) -> f64 {
    t.filter(|i| *i < lib.len).map_or(-1.0, |i| i as f64)
}

/// Gruppen: (Werkzeug, Einträge)
fn order(lib: &Lib, all: &[Value]) -> Vec<(Option<usize>, Vec<Item>)> {
    let mut groups: Vec<(Option<usize>, Vec<usize>)> = vec![];
    for (k, s) in all.iter().enumerate() {
        let tool = lib.for_shape(s);
        match groups.iter_mut().find(|g| g.0 == tool) {
            Some(g) => g.1.push(k),
            None => groups.push((tool, vec![k])),
        }
    }
    let has = |g: &(Option<usize>, Vec<usize>), m: &str| g.1.iter().any(|&k| mode_of(&all[k]).as_str() == Some(m)) as i32 as f64;
    let outside = |k: usize| matches!(mode_of(&all[k]).as_str(), Some("outside"));
    groups.sort_by(|a, b| {
        [
            has(a, "thread") - has(b, "thread"),
            outside_any(a, &outside) - outside_any(b, &outside),
            dia(lib, a.0) - dia(lib, b.0),
            lib_index(lib, a.0) - lib_index(lib, b.0),
        ]
        .into_iter()
        .find_map(cmp_num)
        .unwrap_or(Ordering::Equal)
    });
    let mut out: Vec<(Option<usize>, Vec<Item>)> = vec![];
    let mut push = |tool: Option<usize>, list: Vec<Item>| {
        if list.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(last) if last.0 == tool => last.1.extend(list),
            _ => out.push((tool, list)),
        }
    };
    for (tool, list) in groups {
        let mut rests: Vec<(usize, Vec<Item>)> = vec![];
        for &k in &list {
            if let Some(r) = lib.rest(&all[k]) {
                match rests.iter_mut().find(|x| x.0 == r) {
                    Some(x) => x.1.push(Item::Rest(k)),
                    None => rests.push((r, vec![Item::Rest(k)])),
                }
            }
        }
        if rests.is_empty() {
            push(tool, list.into_iter().map(Item::Shape).collect());
            continue;
        }
        push(tool, list.iter().filter(|&&k| !outside(k)).map(|&k| Item::Shape(k)).collect());
        // größeres Restwerkzeug zuerst
        rests.sort_by(|a, b| cmp_num(dia(lib, Some(b.0)) - dia(lib, Some(a.0))).unwrap_or(Ordering::Equal));
        for (r, l) in rests {
            push(Some(r), l);
        }
        push(tool, list.iter().filter(|&&k| outside(k)).map(|&k| Item::Shape(k)).collect());
    }
    out
}

fn outside_any(g: &(Option<usize>, Vec<usize>), outside: &impl Fn(usize) -> bool) -> f64 {
    g.1.iter().any(|&k| outside(k)) as i32 as f64
}

/// Befehl `tool_groups`: { shapes, lib, libLen, active } (Werkzeuge wie beim Fräs-Auftrag) →
/// [{ tool: Nummer in lib | null, shapes: [Eintrag] }], Eintrag = { at: Nummer in shapes } (die Form selbst),
/// { shape: Form } (weitere Bearbeitung einer Form, ops) oder { restOf: Eintrag, id } (Restmaterial-Durchgang)
pub fn run(a: &Value) -> Result<Value, String> {
    let empty: Vec<Value> = vec![];
    let input = get(a, "shapes").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&empty);
    let lib_list = get(a, "lib").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&empty);
    let lib = Lib {
        list: lib_list,
        len: get(a, "libLen")
            .and_then(|v| v.as_u64())
            .map_or(lib_list.len(), |l| (l as usize).min(lib_list.len())),
        active: get(a, "active")
            .and_then(|v| v.as_u64())
            .map(|i| i as usize)
            .filter(|i| *i < lib_list.len()),
    };
    let (all, bases) = expand_ops(input);
    // Nummer der Form in shapes (die Formen selbst stehen in der erweiterten Liste in derselben Reihenfolge)
    let mut at: Vec<Option<usize>> = vec![];
    let mut next = 0;
    for b in &bases {
        at.push(if b.is_none() {
            next += 1;
            Some(next - 1)
        } else {
            None
        });
    }
    let item = |k: usize| match at[k] {
        Some(i) => json!({ "at": i }),
        None => json!({ "shape": all[k] }),
    };
    let groups: Vec<Value> = order(&lib, &all)
        .into_iter()
        .map(|(tool, list)| {
            let shapes: Vec<Value> = list
                .into_iter()
                .map(|it| match it {
                    Item::Shape(k) => item(k),
                    Item::Rest(k) => json!({ "restOf": item(k), "id": format!("{}#rest", js(get(&all[k], "id"))) }),
                })
                .collect();
            json!({ "tool": tool, "shapes": shapes })
        })
        .collect();
    Ok(json!(groups))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Value {
        json!([{ "id": "big", "diameter": 6 }, { "id": "small", "diameter": 2 }, { "id": "v", "diameter": 3 }])
    }

    #[test]
    fn outside_last_smaller_first_rest_between() {
        let shapes = json!([
            { "id": "a", "toolId": "big", "millingMode": "outside" },
            { "id": "b", "toolId": "big", "millingMode": "pocket", "restToolId": "small" },
            { "id": "c", "toolId": "v", "millingMode": "vcarve" },
        ]);
        let r = run(&json!({ "shapes": shapes, "lib": lib(), "libLen": 3, "active": 0 })).unwrap();
        // v-carve (3 mm, no outside) first; then the big tool inside, the rest pass with the small one, then cutting out
        assert_eq!(
            r,
            json!([
                { "tool": 2, "shapes": [{ "at": 2 }] },
                { "tool": 0, "shapes": [{ "at": 1 }] },
                { "tool": 1, "shapes": [{ "restOf": { "at": 1 }, "id": "b#rest" }] },
                { "tool": 0, "shapes": [{ "at": 0 }] },
            ])
        );
    }

    #[test]
    fn threads_at_the_end_and_unknown_tool_takes_the_active_one() {
        let shapes = json!([{ "id": "t", "toolId": "small", "millingMode": "thread" }, { "id": "x", "toolId": "missing", "millingMode": "outside" }]);
        let r = run(&json!({ "shapes": shapes, "lib": lib(), "libLen": 3, "active": 2 })).unwrap();
        assert_eq!(
            r,
            json!([{ "tool": 2, "shapes": [{ "at": 1 }] }, { "tool": 1, "shapes": [{ "at": 0 }] }])
        );
    }
}
