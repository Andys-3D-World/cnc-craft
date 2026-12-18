//! WERKZEUG-GRUPPEN – welche Formen mit welchem Werkzeug gefräst werden, in welcher Reihenfolge (früher orderToolGroups
//! in `src/cam.ts`, für die Übersicht „Werkzeuge im Auftrag“ im Reiter „Fräsen“)
//!
//! Dieselbe Ordnung wie beim G-Code (tool_groups in `millgcode.rs`), hier aber auf den rohen Formen des Fensters:
//!  1. Gewinde zum Schluss (Kern-Loch bzw. Bolzen muss vorher fertig sein)
//!  2. Werkzeuge, die Teile ausschneiden (außen), zuletzt – sonst liegt das Teil schon lose
//!  3. sonst kleineres Werkzeug zuerst, dann Reihenfolge in der Bibliothek
//!  Eine Reihenfolge von Hand (toolOrder) kommt vor 2. und 3.; Gewinde bleiben auch dann am Schluss
//!  4. Restmaterial: nach dem eigenen Werkzeug ein zweiter Durchgang mit dem kleineren (größeres zuerst); schneidet die
//!     Gruppe auch aus, wird sie geteilt: erst innen, dann Restmaterial, dann ausschneiden

use crate::milljob::{expand_ops, get, jn, js, mode_of, Lib};
use crate::startheight::{by_stage, resolve, Item as StartItem, Start};
use serde_json::{json, Value};
use std::cmp::Ordering;

/// Ein Eintrag einer Gruppe: Form (Nummer in der erweiterten Liste) oder Restmaterial-Durchgang einer Form
#[derive(Clone, Copy, PartialEq)]
enum Item {
    Shape(usize),
    Rest(usize),
    /// V-Carve mit flachem Boden (Issue #30): der Schaftfräser räumt vor dem Stichel aus
    Clear(usize),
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

/// Gruppen: (Werkzeug, Einträge); `by_hand` = Reihenfolge der Werkzeuge von Hand, nicht genannte danach
fn order_by(lib: &Lib, all: &[Value], by_hand: &[Option<usize>]) -> Vec<(Option<usize>, Vec<Item>)> {
    let mut groups: Vec<(Option<usize>, Vec<usize>)> = vec![];
    for (k, s) in all.iter().enumerate() {
        let tool = lib.for_shape(s);
        match groups.iter_mut().find(|g| g.0 == tool) {
            Some(g) => g.1.push(k),
            None => groups.push((tool, vec![k])),
        }
    }
    let has = |g: &(Option<usize>, Vec<usize>), m: &str| g.1.iter().any(|&k| mode_of(&all[k]).as_str() == Some(m)) as i32 as f64;
    let rank = |t: Option<usize>| by_hand.iter().position(|x| *x == t).unwrap_or(by_hand.len()) as f64;
    let outside = |k: usize| matches!(mode_of(&all[k]).as_str(), Some("outside"));
    groups.sort_by(|a, b| {
        [
            has(a, "thread") - has(b, "thread"),
            rank(a.0) - rank(b.0),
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
        // V-Carve mit flachem Boden: Schaftfräser vor dem Stichel (wie tool_groups in millgcode.rs)
        let mut clears: Vec<(usize, Vec<Item>)> = vec![];
        for &k in &list {
            if let Some(c) = lib.v_clear(&all[k]) {
                match clears.iter_mut().find(|x| x.0 == c) {
                    Some(x) => x.1.push(Item::Clear(k)),
                    None => clears.push((c, vec![Item::Clear(k)])),
                }
            }
        }
        for (c, l) in clears {
            push(Some(c), l);
        }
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

/// Formen in Stufen nach ihrer Starthöhe (startheight.rs); ohne Starthöhen eine Stufe mit allem
fn stages(all: &[Value], bases: &[Option<usize>]) -> Vec<Vec<usize>> {
    let n = |v: Option<&Value>| v.and_then(|x| x.as_f64()).unwrap_or(0.0);
    let start = |s: &Value| match get(s, "millStart") {
        _ if matches!(mode_of(s).as_str(), Some("face" | "vplug")) => Start::Top,
        Some(Value::String(p)) if p == "pocket" => Start::Pocket,
        v if n(v) > 0.0 => Start::At(n(v)),
        _ => Start::Top,
    };
    if all.iter().all(|s| start(s) == Start::Top) {
        return vec![(0..all.len()).collect()];
    }
    let items: Vec<StartItem> = all
        .iter()
        .zip(bases)
        .map(|(s, base)| {
            let closed = get(s, "type").and_then(|t| t.as_str()) == Some("circle") || get(s, "closed") == Some(&Value::Bool(true));
            let pts: Vec<[f64; 2]> = match get(s, "points").and_then(|p| p.as_array()) {
                Some(l) if !l.is_empty() => l.iter().map(|p| [n(get(p, "x")), n(get(p, "y"))]).collect(),
                _ => {
                    let (x, y, r) = (n(get(s, "x")), n(get(s, "y")), n(get(s, "w")).abs());
                    (0..48)
                        .map(|i| (i as f64 * std::f64::consts::TAU / 48.0).sin_cos())
                        .map(|(a, b)| if closed { [x + r * b, y + r * a] } else { [x, y] })
                        .collect()
                }
            };
            StartItem {
                pts,
                closed,
                pocket: mode_of(s).as_str() == Some("pocket"),
                depth: n(get(s, "millingDepth")).abs(),
                start: start(s),
                island: closed && base.is_none() && start(s) == Start::Top,
                base: *base,
                reach: 0.0,
            }
        })
        .collect();
    by_stage(&resolve(&items), |k| mode_of(&all[k]).as_str() == Some("outside"))
}

/// Befehl `tool_groups`: { shapes, lib, libLen, active } (Werkzeuge wie beim Fräs-Auftrag) →
/// [{ tool: Nummer in lib | null, shapes: [Eintrag] }], Eintrag = { at: Nummer in shapes } (die Form selbst),
/// { shape: Form } (weitere Bearbeitung einer Form, ops), { restOf: Eintrag, id } (Restmaterial-Durchgang) oder
/// { clearOf: Eintrag, id } (Schaftfräser räumt den flachen Boden eines V-Carve vorher aus)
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
    // Reihenfolge von Hand: Nummern in lib, null = „Standard“ (wie toolOrder in milljob.rs)
    let by_hand: Vec<Option<usize>> =
        get(a, "toolOrder").and_then(|v| v.as_array()).map(|l| l.iter().map(|v| v.as_u64().map(|t| t as usize)).collect()).unwrap_or_default();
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
    // Starthöhe: erst die Taschen, dann was auf ihrem Boden liegt, Ausschneiden zuletzt (wie im G-Code)
    let mut ordered: Vec<(Option<usize>, Vec<Item>)> = vec![];
    for stage in stages(&all, &bases) {
        let part: Vec<Value> = stage.iter().map(|&k| all[k].clone()).collect();
        for (tool, list) in order_by(&lib, &part, &by_hand) {
            let list = list.into_iter().map(|it| match it {
                Item::Shape(k) => Item::Shape(stage[k]),
                Item::Rest(k) => Item::Rest(stage[k]),
                Item::Clear(k) => Item::Clear(stage[k]),
            });
            match ordered.last_mut() {
                Some(last) if last.0 == tool => last.1.extend(list),
                _ => ordered.push((tool, list.collect())),
            }
        }
    }
    let groups: Vec<Value> = ordered
        .into_iter()
        .map(|(tool, list)| {
            let shapes: Vec<Value> = list
                .into_iter()
                .map(|it| match it {
                    Item::Shape(k) => item(k),
                    Item::Rest(k) => json!({ "restOf": item(k), "id": format!("{}#rest", js(get(&all[k], "id"))) }),
                    Item::Clear(k) => json!({ "clearOf": item(k), "id": format!("{}#clear", js(get(&all[k], "id"))) }),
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
    fn order_by_hand_wins_but_rest_and_threads_keep_their_place() {
        let shapes = json!([
            { "id": "a", "toolId": "big", "millingMode": "outside" },
            { "id": "b", "toolId": "big", "millingMode": "pocket", "restToolId": "small" },
            { "id": "c", "toolId": "v", "millingMode": "vcarve" },
            { "id": "t", "toolId": "small", "millingMode": "thread" },
        ]);
        let tools = |order: Value| -> Vec<u64> {
            let r = run(&json!({ "shapes": shapes, "lib": lib(), "libLen": 3, "active": 0, "toolOrder": order })).unwrap();
            r.as_array().unwrap().iter().map(|g| g["tool"].as_u64().unwrap()).collect()
        };
        assert_eq!(tools(json!([])), [2, 0, 1, 0, 1]);
        assert_eq!(tools(json!([0, 2])), [0, 1, 0, 2, 1]);
        // the thread stays last even when its tool is named first; a tool that is not named comes after the named ones
        assert_eq!(tools(json!([1, 0])), [0, 1, 0, 2, 1]);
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
