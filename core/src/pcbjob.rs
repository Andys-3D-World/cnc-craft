//! PLATINE → FORMEN, nur in Rust (früher `src/pcb/pcbJob.ts`, `gerberBox`, `bySize`):
//! Rolle einer Datei aus X2-Angabe oder Namen, Platinenkontur aus losen Strichen, Platine aus allen Dateien, Löcher neben der
//! Platine, Werkzeug für ein Loch, Langloch als Vieleck und alle Formen (Isolation, Löcher, Kontur) auf dem Bett.
//! Aufrufe [Name, Argumente …], wie das Fenster sie schickt (pcbJob.ts). Fälle: `tests/fixtures/pcbjob-cases.json.gz`.
//! Rechnet wie JavaScript (Math.hypot, Math.cos/sin, stabile Sortierung), damit die Formen gleich bleiben.
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;
use serde_json::{json, Map, Value};

type Pt = [f64; 2];

fn f(v: Option<&Value>) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(f64::NAN)
}
fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|o| o.get(k))
}
fn pt(v: &Value) -> Pt {
    [f(v.get(0)), f(v.get(1))]
}
fn pts(v: Option<&Value>) -> Vec<Pt> {
    v.and_then(|x| x.as_array()).map(|a| a.iter().map(pt).collect()).unwrap_or_default()
}
fn xy(v: &Value) -> Pt {
    [f(get(v, "x")), f(get(v, "y"))]
}
fn obj_xy(p: Pt) -> Value {
    json!({ "x": p[0], "y": p[1] })
}
/// Math.min / Math.max über eine Liste (leer: ±Infinity)
fn min_of(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::INFINITY, |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) })
}
fn max_of(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::NEG_INFINITY, |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) })
}
fn polygon_area(l: &[Pt]) -> f64 {
    let mut a = 0.0;
    let n = l.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += l[j][0] * l[i][1] - l[i][0] * l[j][1];
        j = i;
    }
    a / 2.0
}

// ---------------- Rolle ----------------

/// `.` in einem regulären Ausdruck: alles außer Zeilenende
fn line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}
/// /^copper,.*,<side>/
fn copper_side(f: &str, side: &str) -> bool {
    let Some(rest) = f.strip_prefix("copper,") else { return false };
    let want = format!(",{side}");
    let mut from = 0;
    while let Some(i) = rest[from..].find(&want) {
        let at = from + i;
        if !rest[..at].chars().any(line_end) {
            return true;
        }
        from = at + 1;
    }
    false
}
/// Ein Stück eines Musters: fester Text, eines von [._-] (Pflicht oder wahlweise), oder eine von mehreren Fortsetzungen
enum Tok {
    Lit(&'static str),
    Sep,
    OptSep,
    OptLit(&'static str),
    Alt(&'static [&'static str]),
}
const SEP: [char; 3] = ['.', '_', '-'];
/// Passt das Muster an Stelle i? (Rückverfolgung für wahlweise Teile)
fn at(s: &[char], i: usize, toks: &[Tok]) -> bool {
    let Some((t, rest)) = toks.split_first() else { return true };
    let lit = |w: &str, i: usize| -> Option<usize> {
        let w: Vec<char> = w.chars().collect();
        (s.len() >= i + w.len() && s[i..i + w.len()] == w[..]).then_some(i + w.len())
    };
    match t {
        Tok::Lit(w) => lit(w, i).is_some_and(|j| at(s, j, rest)),
        Tok::Sep => s.get(i).is_some_and(|c| SEP.contains(c)) && at(s, i + 1, rest),
        Tok::OptSep => (s.get(i).is_some_and(|c| SEP.contains(c)) && at(s, i + 1, rest)) || at(s, i, rest),
        Tok::OptLit(w) => lit(w, i).is_some_and(|j| at(s, j, rest)) || at(s, i, rest),
        Tok::Alt(ws) => ws.iter().any(|w| lit(w, i).is_some_and(|j| at(s, j, rest))),
    }
}
/// Kommt das Muster irgendwo vor?
fn has(s: &[char], toks: &[Tok]) -> bool {
    (0..=s.len()).any(|i| at(s, i, toks))
}
fn ends_ext(n: &str, exts: &[&str]) -> bool {
    exts.iter().any(|e| n.ends_with(&format!(".{e}")))
}
/// \w in JavaScript (ohne u-Schalter)
fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Rolle aus Datei-Angabe (X2) oder Namen: "top" | "bottom" | "outline" | "drill" | "ignore"
pub fn guess_role(name: &str, func: &str) -> &'static str {
    let fl = func.to_lowercase();
    if !fl.is_empty() {
        if copper_side(&fl, "top") {
            return "top";
        }
        if copper_side(&fl, "bot") {
            return "bottom";
        }
        if fl.starts_with("profile") {
            return "outline";
        }
        if fl.starts_with("plated") || fl.starts_with("nonplated") {
            return "drill";
        }
        return "ignore";
    }
    let low = name.to_lowercase();
    let n = match low.rfind(['/', '\\']) {
        Some(i) => &low[i + 1..],
        None => &low[..],
    };
    let c: Vec<char> = n.chars().collect();
    let fab = (0..c.len()).any(|i| c[i..].starts_with(&['f', 'a', 'b']) && c.get(i + 3).is_none_or(|&x| !word(x)));
    if ["mask", "paste", "silk", "legend", "courtyard"].iter().any(|w| n.contains(w))
        || fab
        || ends_ext(n, &["gts", "gbs", "gto", "gbo", "gtp", "gbp", "stc", "sts", "plc", "pls", "crc", "crs"])
    {
        return "ignore";
    }
    if has(&c, &[Tok::Lit("f"), Tok::Sep, Tok::Lit("cu")])
        || has(&c, &[Tok::Lit("copper"), Tok::OptSep, Tok::Lit("top")])
        || has(&c, &[Tok::Lit("top"), Tok::OptSep, Tok::Alt(&["copper", "layer"])])
        || ends_ext(n, &["gtl", "cmp", "top"])
    {
        return "top";
    }
    if has(&c, &[Tok::Lit("b"), Tok::Sep, Tok::Lit("cu")])
        || has(&c, &[Tok::Lit("copper"), Tok::OptSep, Tok::Lit("bot")])
        || has(&c, &[Tok::Lit("bot"), Tok::OptLit("tom"), Tok::OptSep, Tok::Alt(&["copper", "layer"])])
        || ends_ext(n, &["gbl", "sol", "bot"])
    {
        return "bottom";
    }
    if has(&c, &[Tok::Lit("edge"), Tok::OptSep, Tok::Lit("cuts")])
        || n.contains("outline")
        || n.contains("profile")
        || has(&c, &[Tok::Lit("board"), Tok::OptSep, Tok::Lit("shape")])
        || ends_ext(n, &["gko", "gm1", "gml", "gm3", "oln", "dim"])
    {
        return "outline";
    }
    "ignore"
}

/// Was `guess_role` weglässt: Lötstopp und Beschriftung, je Seite. "maskTop" | "maskBottom" | "silkTop" | "silkBottom",
/// sonst "ignore"
pub fn guess_more(name: &str, func: &str) -> &'static str {
    let pick = |mask: bool, top: bool| match (mask, top) {
        (true, true) => "maskTop",
        (true, false) => "maskBottom",
        (false, true) => "silkTop",
        (false, false) => "silkBottom",
    };
    let fl = func.to_lowercase();
    if !fl.is_empty() {
        let mut part = fl.split(',').map(str::trim);
        let mask = match part.next() {
            Some("soldermask") => true,
            Some("legend") => false,
            _ => return "ignore",
        };
        return match part.next() {
            Some("top") => pick(mask, true),
            Some("bot") => pick(mask, false),
            _ => "ignore",
        };
    }
    let low = name.to_lowercase();
    let n = low.rsplit(['/', '\\']).next().unwrap_or(&low);
    for (e, r) in [("gts", "maskTop"), ("gbs", "maskBottom"), ("gto", "silkTop"), ("gbo", "silkBottom"), ("stc", "maskTop"), ("sts", "maskBottom"), ("plc", "silkTop"), ("pls", "silkBottom")] {
        if ends_ext(n, &[e]) {
            return r;
        }
    }
    // „Lötstopp“ heißt auf Englisch auch „stop mask“: dieses „top“ meint nicht die Oberseite
    let n = n.replace("stop", "____");
    let mask = n.contains("mask");
    if n.contains("paste") || !(mask || n.contains("silk") || n.contains("legend")) {
        return "ignore";
    }
    let c: Vec<char> = n.chars().collect();
    let kind = &["mask", "silk"];
    for (l, top) in [("f", true), ("b", false)] {
        let at_start = |i: usize| i == 0 || !c[i - 1].is_ascii_alphanumeric();
        if (0..c.len()).any(|i| at_start(i) && at(&c, i, &[Tok::Lit(l), Tok::Sep, Tok::Alt(kind)])) {
            return pick(mask, top);
        }
    }
    // steht beides im Namen (zum Beispiel im Namen der Platine), zählt das hintere
    let last = |w: &[&str]| w.iter().filter_map(|w| n.rfind(w)).max();
    match (last(&["top", "front"]), last(&["bot", "back"])) {
        (Some(t), b) if b.is_none_or(|b| t > b) => pick(mask, true),
        (_, Some(_)) => pick(mask, false),
        _ => "ignore",
    }
}

/// Beschriftung als Linien zum Gravieren: Striche, die aneinander anschließen, als ein Zug; gefüllte Flächen als Umriss.
/// Was mehr als `over` mm neben dem Rechteck liegt (Zeichnungsrahmen, Schriftfeld), fällt weg. → [{ pts, closed }]
pub fn silk_paths(objs: &[Value], bx: &Value, over: f64) -> Value {
    let b = box_of(bx);
    let near = |p: &Pt| p[0] >= b.x0 - over && p[0] <= b.x1 + over && p[1] >= b.y0 - over && p[1] <= b.y1 + over;
    let mut out: Vec<(Vec<Pt>, bool)> = vec![];
    let mut open = false;
    for o in objs.iter().filter(|o| get(o, "dark") == Some(&Value::Bool(true))) {
        match get(o, "k").and_then(Value::as_str) {
            Some("stroke") => {
                let (a, e) = (pt(get(o, "a").unwrap_or(&Value::Null)), pt(get(o, "b").unwrap_or(&Value::Null)));
                if !near(&a) || !near(&e) {
                    open = false;
                    continue;
                }
                match out.last_mut() {
                    Some((l, false)) if open && hypot2(l[l.len() - 1][0] - a[0], l[l.len() - 1][1] - a[1]) < 1e-6 => l.push(e),
                    _ => out.push((vec![a, e], false)),
                }
                open = true;
                continue;
            }
            Some("poly") => out.push((pts(get(o, "p")), true)),
            _ => {
                for s in get(o, "parts").and_then(Value::as_array).into_iter().flatten().filter(|s| get(s, "on") == Some(&Value::Bool(true))) {
                    match get(s, "c") {
                        Some(c) => {
                            let (x, y, r) = (f(c.get(0)), f(c.get(1)), f(c.get(2)));
                            out.push(((0..24).map(|k| f64::from(k) * std::f64::consts::PI / 12.0).map(|w| [x + r * jsmath::cos(w), y + r * jsmath::sin(w)]).collect(), true));
                        }
                        None => out.push((pts(get(s, "p")), true)),
                    }
                }
            }
        }
        open = false;
    }
    let long = |l: &[Pt]| l.windows(2).any(|w| hypot2(w[1][0] - w[0][0], w[1][1] - w[0][1]) > 1e-6);
    let list: Vec<Value> = out
        .into_iter()
        .filter(|(l, closed)| l.len() > if *closed { 2 } else { 1 } && l.iter().all(near) && long(l))
        .map(|(mut l, mut closed)| {
            // Striche, die wieder am Anfang ankommen: geschlossen
            if !closed && l.len() > 3 && hypot2(l[0][0] - l[l.len() - 1][0], l[0][1] - l[l.len() - 1][1]) < 1e-6 {
                l.pop();
                closed = true;
            }
            json!({ "pts": l.iter().map(|&p| obj_xy(p)).collect::<Vec<_>>(), "closed": closed })
        })
        .collect();
    json!(list)
}

// ---------------- Kontur ----------------

/// Striche zu geschlossenen Umrissen verbinden (Enden näher als tol); Rest = offene Linien. Der größte Umriss zuerst,
/// doppelt gezeichnete nur einmal
pub fn outline_loops(lines: &[Vec<Pt>], tol: f64) -> (Vec<Vec<Pt>>, usize) {
    let near = |a: Pt, b: Pt| hypot2(a[0] - b[0], a[1] - b[1]) <= tol;
    let mut pool: Vec<Vec<Pt>> = lines.iter().filter(|l| l.len() > 1 && l.iter().any(|&p| !near(p, l[0]))).cloned().collect();
    let mut loops: Vec<Vec<Pt>> = Vec::new();
    let mut open = 0;
    while let Some(mut cur) = pool.pop() {
        let mut grew = true;
        while grew && !(cur.len() > 2 && near(cur[0], cur[cur.len() - 1])) {
            grew = false;
            for i in 0..pool.len() {
                let l = &pool[i];
                let (e, s) = (cur[cur.len() - 1], cur[0]);
                if near(e, l[0]) {
                    cur.extend_from_slice(&l[1..]);
                } else if near(e, l[l.len() - 1]) {
                    cur.extend(l[..l.len() - 1].iter().rev());
                } else if near(s, l[l.len() - 1]) {
                    let mut n = l[..l.len() - 1].to_vec();
                    n.extend_from_slice(&cur);
                    cur = n;
                } else if near(s, l[0]) {
                    let mut n: Vec<Pt> = l[1..].iter().rev().copied().collect();
                    n.extend_from_slice(&cur);
                    cur = n;
                } else {
                    continue;
                }
                pool.remove(i);
                grew = true;
                break;
            }
        }
        if cur.len() > 3 && near(cur[0], cur[cur.len() - 1]) {
            cur.pop();
            loops.push(cur);
        } else {
            open += 1;
        }
    }
    let mut out: Vec<Vec<Pt>> = loops.into_iter().filter(|l| polygon_area(l).abs() > 0.01).collect();
    out.sort_by(|a, b| {
        let d = polygon_area(b).abs() - polygon_area(a).abs();
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let bx = |l: &[Pt]| [min_of(l.iter().map(|p| p[0])), min_of(l.iter().map(|p| p[1])), max_of(l.iter().map(|p| p[0])), max_of(l.iter().map(|p| p[1]))];
    let keep: Vec<bool> = (0..out.len())
        .map(|i| {
            let b = bx(&out[i]);
            !(0..i).any(|j| {
                let o = bx(&out[j]);
                o.iter().zip(b.iter()).all(|(v, w)| (v - w).abs() < 0.02) && (polygon_area(&out[j]).abs() - polygon_area(&out[i]).abs()).abs() < 0.05
            })
        })
        .collect();
    (out.into_iter().zip(keep).filter(|(_, k)| *k).map(|(l, _)| l).collect(), open)
}

// ---------------- Platine ----------------

#[derive(Clone, Copy)]
struct Box2 {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}
fn box_json(b: &Box2) -> Value {
    json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })
}
fn box_of(v: &Value) -> Box2 {
    Box2 { x0: f(get(v, "x0")), y0: f(get(v, "y0")), x1: f(get(v, "x1")), y1: f(get(v, "y1")) }
}

/// Umriss aller dunklen Teile (gerberBox); None = nichts
fn gerber_box(objs: &[Value]) -> Option<Box2> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut add = |x: f64, y: f64, r: f64| {
        x0 = jsmin(x0, x - r);
        y0 = jsmin(y0, y - r);
        x1 = jsmax(x1, x + r);
        y1 = jsmax(y1, y + r);
    };
    for o in objs {
        if get(o, "dark") != Some(&Value::Bool(true)) {
            continue;
        }
        match get(o, "k").and_then(|k| k.as_str()) {
            Some("stroke") => {
                let (a, b, r) = (pt(get(o, "a").unwrap_or(&Value::Null)), pt(get(o, "b").unwrap_or(&Value::Null)), f(get(o, "r")));
                add(a[0], a[1], r);
                add(b[0], b[1], r);
            }
            Some("poly") => {
                for p in pts(get(o, "p")) {
                    add(p[0], p[1], 0.0);
                }
            }
            _ => {
                for s in get(o, "parts").and_then(|p| p.as_array()).into_iter().flatten() {
                    if get(s, "on") != Some(&Value::Bool(true)) {
                        continue;
                    }
                    if let Some(c) = get(s, "c") {
                        add(f(c.get(0)), f(c.get(1)), f(c.get(2)));
                    } else {
                        for p in pts(get(s, "p")) {
                            add(p[0], p[1], 0.0);
                        }
                    }
                }
            }
        }
    }
    (x1 >= x0).then_some(Box2 { x0, y0, x1, y1 })
}
fn jsmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}
fn jsmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// Platine aus allen zugeordneten Dateien ({ role, gerber: {lines, objs}, drill: {holes, slots} }); null = nichts Brauchbares
pub fn board_of(files: &[Value]) -> Value {
    let role = |f: &Value| get(f, "role").and_then(|r| r.as_str()).unwrap_or("").to_string();
    let drill_list = |k: &str| -> Vec<Value> {
        files.iter().filter(|f| role(f) == "drill").flat_map(|f| get(f, "drill").and_then(|d| get(d, k)).and_then(|h| h.as_array()).cloned().unwrap_or_default()).collect()
    };
    let (holes, slots) = (drill_list("holes"), drill_list("slots"));
    let lines: Vec<Vec<Pt>> = files
        .iter()
        .filter(|f| role(f) == "outline")
        .flat_map(|f| get(f, "gerber").and_then(|g| get(g, "lines")).and_then(|l| l.as_array()).cloned().unwrap_or_default())
        .map(|l| pts(Some(&l)))
        .collect();
    let (loops, open) = outline_loops(&lines, 0.05);
    let mut bx: Option<Box2> = None;
    let mut grow = |b: Option<Box2>| {
        if let Some(b) = b {
            bx = Some(match bx {
                Some(a) => Box2 { x0: jsmin(a.x0, b.x0), y0: jsmin(a.y0, b.y0), x1: jsmax(a.x1, b.x1), y1: jsmax(a.y1, b.y1) },
                None => b,
            });
        }
    };
    if let Some(l) = loops.first() {
        grow(Some(Box2 { x0: min_of(l.iter().map(|p| p[0])), y0: min_of(l.iter().map(|p| p[1])), x1: max_of(l.iter().map(|p| p[0])), y1: max_of(l.iter().map(|p| p[1])) }));
    } else {
        for fl in files {
            let r = role(fl);
            if r == "top" || r == "bottom" {
                if let Some(g) = get(fl, "gerber").filter(|g| !g.is_null()) {
                    grow(gerber_box(get(g, "objs").and_then(|o| o.as_array()).map(|a| a.as_slice()).unwrap_or(&[])));
                }
            }
        }
        for h in &holes {
            let (x, y, d) = (f(get(h, "x")), f(get(h, "y")), f(get(h, "d")));
            grow(Some(Box2 { x0: x - d / 2.0, y0: y - d / 2.0, x1: x + d / 2.0, y1: y + d / 2.0 }));
        }
    }
    match bx {
        None => Value::Null,
        Some(b) => json!({
            "box": box_json(&b),
            "loops": loops.iter().map(|l| l.iter().map(|&p| obj_xy(p)).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "open": open,
            "holes": holes,
            "slots": slots,
            "source": if loops.is_empty() { "content" } else { "outline" },
        }),
    }
}

/// Löcher, die mehr als 0,5 mm neben der Platine liegen
pub fn holes_off(b: &Value) -> usize {
    let bx = box_of(get(b, "box").unwrap_or(&Value::Null));
    let m = 0.5;
    get(b, "holes")
        .and_then(|h| h.as_array())
        .map(|hs| {
            hs.iter()
                .filter(|h| {
                    let (x, y) = (f(get(h, "x")), f(get(h, "y")));
                    x < bx.x0 - m || x > bx.x1 + m || y < bx.y0 - m || y > bx.y1 + m
                })
                .count()
        })
        .unwrap_or(0)
}

/// Löcher nach Durchmesser zusammenfassen (auf 0,01 mm), kleinste zuerst
pub fn by_size(holes: &[Value]) -> Value {
    let mut keys: Vec<f64> = Vec::new();
    let mut groups: Vec<Vec<Value>> = Vec::new();
    for h in holes {
        let k = jsmath::js_round(f(get(h, "d")) * 100.0) / 100.0;
        match keys.iter().position(|&x| x == k || (x.is_nan() && k.is_nan())) {
            Some(i) => groups[i].push(h.clone()),
            None => {
                keys.push(k);
                groups.push(vec![h.clone()]);
            }
        }
    }
    let mut idx: Vec<usize> = (0..keys.len()).collect();
    idx.sort_by(|&a, &b| (keys[a] - keys[b]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    json!(idx.iter().map(|&i| json!({ "d": keys[i], "holes": groups[i] })).collect::<Vec<_>>())
}

// ---------------- Löcher und Werkzeuge ----------------

fn tool_type(t: &Value) -> &str {
    get(t, "type").and_then(|x| x.as_str()).unwrap_or("")
}
/// drill = Bohrer passt, mill = Fräser kleiner als das Loch, no = geht nicht
pub fn hole_mode(d: f64, tool: Option<&Value>) -> &'static str {
    let Some(t) = tool.filter(|t| !t.is_null()) else { return "no" };
    let (ty, dia) = (tool_type(t), f(get(t, "diameter")));
    if (dia - d).abs() <= 0.051 && ty != "vbit" && ty != "chamfer" {
        return "drill";
    }
    if ty == "drill" {
        return "no";
    }
    if (ty == "endmill" || ty == "bullnose" || ty == "ball") && dia < d - 0.05 { "mill" } else { "no" }
}
/// Vorschlag: passender Bohrer, sonst gleich großer Fräser, sonst der größte kleinere Fräser
pub fn pick_hole_tool(d: f64, tools: &[Value]) -> Value {
    let fit = |t: &Value| (f(get(t, "diameter")) - d).abs();
    let mut drills: Vec<&Value> = tools.iter().filter(|t| tool_type(t) == "drill" && fit(t) <= 0.051).collect();
    drills.sort_by(|a, b| (fit(a) - fit(b)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(t) = drills.first() {
        return (*t).clone();
    }
    let mut mills: Vec<&Value> = tools.iter().filter(|t| tool_type(t) == "endmill" && hole_mode(d, Some(t)) != "no").collect();
    mills.sort_by(|a, b| (f(get(b, "diameter")) - f(get(a, "diameter"))).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    mills.first().map_or(Value::Null, |t| (*t).clone())
}

/// Langloch als Vieleck mit runden Enden
pub fn slot_outline(p: &[Pt], d: f64) -> Option<Vec<Pt>> {
    if p.len() != 2 {
        return None;
    }
    let (a, b) = (p[0], p[1]);
    let l = hypot2(b[0] - a[0], b[1] - a[1]);
    let r = d / 2.0;
    if l < 1e-6 {
        return None;
    }
    let w = jsmath::atan2(b[1] - a[1], b[0] - a[0]);
    let n = 24.0;
    let mut out = Vec::new();
    for i in 0..=24 {
        let t = w - std::f64::consts::PI / 2.0 + std::f64::consts::PI * f64::from(i) / n;
        out.push([b[0] + r * jsmath::cos(t), b[1] + r * jsmath::sin(t)]);
    }
    for i in 0..=24 {
        let t = w + std::f64::consts::PI / 2.0 + std::f64::consts::PI * f64::from(i) / n;
        out.push([a[0] + r * jsmath::cos(t), a[1] + r * jsmath::sin(t)]);
    }
    Some(out)
}

// ---------------- Formen ----------------

/// Alle Formen; skipped = Löcher ohne passendes Werkzeug.
/// o = { at, mirror, iso: {lines, toolId, depth} | null, drill: {tools: [[Ø, Werkzeug | null] …], depth} | null,
///       outline: {tool: {id}, depth, tabs} | null }
pub fn build_descs(b: &Value, o: &Value) -> Value {
    let bx = box_of(get(b, "box").unwrap_or(&Value::Null));
    let at = xy(get(o, "at").unwrap_or(&Value::Null));
    let mirror = get(o, "mirror") == Some(&Value::Bool(true));
    // Datei-Koordinaten → Bett: Ecke links unten auf at, Rückseite gespiegelt (um die senkrechte Mittellinie)
    let place = |p: Pt| -> Pt { [at[0] + if mirror { bx.x1 - p[0] } else { p[0] - bx.x0 }, at[1] + p[1] - bx.y0] };
    let m = |l: &[Pt]| -> Vec<Pt> {
        let mut q: Vec<Pt> = l.iter().map(|&p| place(p)).collect();
        if mirror {
            q.reverse();
        }
        q
    };
    let mut out: Vec<Value> = Vec::new();
    let mut skipped = 0usize;
    let mut add = |kind: &str, ty: &str, closed: Value, p: Vec<Pt>, r: f64, mode: &str, depth: f64, tool_id: &Value, tabs: bool, pass: &Value| {
        let mut d = Map::new();
        d.insert("type".into(), json!(ty));
        d.insert("closed".into(), closed);
        d.insert("pts".into(), json!(p.iter().map(|&q| obj_xy(q)).collect::<Vec<_>>()));
        d.insert("r".into(), json!(r));
        d.insert("tabs".into(), json!(tabs));
        d.insert("pass".into(), pass.clone());
        d.insert("kind".into(), json!(kind));
        d.insert("mode".into(), json!(mode));
        d.insert("depth".into(), json!(depth));
        d.insert("toolId".into(), tool_id.clone());
        out.push(Value::Object(d));
    };
    let zero = json!(0);
    if let Some(iso) = get(o, "iso").filter(|v| !v.is_null()) {
        let depth = -f(get(iso, "depth")).abs();
        let tid = get(iso, "toolId").cloned().unwrap_or(Value::Null);
        for l in get(iso, "lines").and_then(|l| l.as_array()).into_iter().flatten() {
            let p: Vec<Pt> = get(l, "pts").and_then(|x| x.as_array()).map(|a| a.iter().map(xy).collect()).unwrap_or_default();
            // „closed“ kommt so zurück, wie es kam
            let closed = get(l, "closed").cloned().unwrap_or(Value::Null);
            add("iso", "polyline", closed, m(&p), 0.0, "on-line", depth, &tid, false, get(l, "pass").unwrap_or(&Value::Null));
        }
    }
    if let Some(dr) = get(o, "drill").filter(|v| !v.is_null()) {
        let depth = -f(get(dr, "depth")).abs();
        let table: Vec<(f64, Value)> = get(dr, "tools").and_then(|t| t.as_array()).into_iter().flatten().map(|e| (f(e.get(0)), e.get(1).cloned().unwrap_or(Value::Null))).collect();
        let tool_for = |d: f64| table.iter().find(|(k, _)| *k == d).map(|(_, t)| t.clone()).filter(|t| !t.is_null());
        for h in get(b, "holes").and_then(|h| h.as_array()).into_iter().flatten() {
            let d = f(get(h, "d"));
            let t = tool_for(d);
            let md = hole_mode(d, t.as_ref());
            let Some(t) = t.filter(|_| md != "no") else {
                skipped += 1;
                continue;
            };
            add("hole", "circle", json!(true), vec![place(xy(h))], d / 2.0, if md == "drill" { "drill" } else { "inside" }, depth, get(&t, "id").unwrap_or(&Value::Null), false, &zero);
        }
        for s in get(b, "slots").and_then(|h| h.as_array()).into_iter().flatten() {
            let d = f(get(s, "d"));
            let line = pts(get(s, "pts"));
            let t = tool_for(d);
            let md = hole_mode(d, t.as_ref());
            // mit einem Bohrer kann man nicht seitlich fräsen
            let Some(t) = t.filter(|t| md != "no" && tool_type(t) != "drill") else {
                skipped += 1;
                continue;
            };
            let id = get(&t, "id").cloned().unwrap_or(Value::Null);
            let ring = if md == "mill" { slot_outline(&line, d) } else { None };
            if let Some(ring) = ring {
                add("slot", "polyline", json!(true), m(&ring), 0.0, "inside", depth, &id, false, &zero);
            } else if md == "drill" {
                add("slot", "polyline", json!(false), line.iter().map(|&p| place(p)).collect(), 0.0, "on-line", depth, &id, false, &zero);
            } else {
                skipped += 1;
            }
        }
    }
    if let Some(ol) = get(o, "outline").filter(|v| !v.is_null()) {
        let depth = -f(get(ol, "depth")).abs();
        let id = get(ol, "tool").and_then(|t| get(t, "id")).cloned().unwrap_or(Value::Null);
        let tabs = get(ol, "tabs") == Some(&Value::Bool(true));
        for (i, l) in get(b, "loops").and_then(|l| l.as_array()).into_iter().flatten().enumerate() {
            let p: Vec<Pt> = l.as_array().map(|a| a.iter().map(xy).collect()).unwrap_or_default();
            add("outline", "polyline", json!(true), m(&p), 0.0, if i == 0 { "outside" } else { "inside" }, depth, &id, i == 0 && tabs, &zero);
        }
    }
    json!({ "descs": out, "skipped": skipped })
}

/// Breite der Nut, die ein V-Stichel in dieser Tiefe schneidet (Schaftfräser: sein Ø). Werkzeug: type, diameter, angle, tipDia
/// Im Fenster mit dessen Tangens (jsmath::with_window): die Breite geht in die Isolationsbahnen und soll Stelle für Stelle gleich bleiben
pub fn cut_width(tool: &Value, depth: f64) -> f64 {
    // Zahlen wie im Fenster (Number(…): fehlt = NaN, keine endliche als Text)
    let n = |k: &str| crate::jobtext::js_number(get(tool, k));
    match get(tool, "type").and_then(|v| v.as_str()) {
        Some("vbit" | "chamfer" | "countersink") => mn(
            n("diameter"),
            mx(0.0, n("tipDia")) + 2.0 * depth.abs() * jsmath::with_window(|| jsmath::tan(mx(1.0, mn(170.0, n("angle"))) * std::f64::consts::PI / 360.0)),
        ),
        _ => n("diameter"),
    }
}

/// Ein Aufruf [Name, Argumente …]; unbekannt oder unbrauchbar = null
pub fn call(c: &[Value]) -> Value {
    let a = |i: usize| c.get(i).unwrap_or(&Value::Null);
    let arr = |i: usize| a(i).as_array().cloned().unwrap_or_default();
    match c.first().and_then(|n| n.as_str()) {
        Some("role") => json!(guess_role(a(1).as_str().unwrap_or(""), a(2).as_str().unwrap_or(""))),
        Some("loops") => {
            let lines: Vec<Vec<Pt>> = arr(1).iter().map(|l| pts(Some(l))).collect();
            let tol = a(2).as_f64().unwrap_or(0.05);
            let (loops, open) = outline_loops(&lines, tol);
            json!({ "loops": loops.iter().map(|l| l.iter().map(|&p| obj_xy(p)).collect::<Vec<_>>()).collect::<Vec<_>>(), "open": open })
        }
        Some("board") => board_of(&arr(1)),
        Some("holesOff") => json!(holes_off(a(1))),
        Some("gerberBox") => gerber_box(&arr(1)).map_or(Value::Null, |b| box_json(&b)),
        Some("bySize") => by_size(&arr(1)),
        Some("holeMode") => json!(hole_mode(f(Some(a(1))), Some(a(2)))),
        Some("pickHoleTool") => pick_hole_tool(f(Some(a(1))), &arr(2)),
        Some("slotOutline") => slot_outline(&pts(Some(a(1))), f(Some(a(2)))).map_or(Value::Null, |l| json!(l.iter().map(|&p| obj_xy(p)).collect::<Vec<_>>())),
        Some("build") => build_descs(a(1), a(2)),
        // Datei erkennen (pcbparse.rs) und Breite der Nut: ["looksLikeExcellon", Text] …, ["cutWidth", Werkzeug, Tiefe]
        Some("looksLikeExcellon") => json!(crate::pcbparse::looks_like_excellon(a(1).as_str().unwrap_or(""))),
        Some("surelyExcellon") => json!(crate::pcbparse::surely_excellon(a(1).as_str().unwrap_or(""))),
        Some("looksLikeGerber") => json!(crate::pcbparse::looks_like_gerber(a(1).as_str().unwrap_or(""))),
        Some("cutWidth") => {
            // keine endliche Zahl als Text wie String() im Fenster
            let w = cut_width(a(1), crate::jobtext::js_number(c.get(2)));
            if w.is_finite() { json!(w) } else { json!(jsmath::js_num(w)) }
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn cut_width_of_tools() {
        use serde_json::json;
        assert_eq!(cut_width(&json!({ "type": "endmill", "diameter": 0.8, "angle": 30, "tipDia": 0.1 }), 0.1), 0.8);
        let v = cut_width(&json!({ "type": "vbit", "diameter": 3.175, "angle": 30, "tipDia": 0.1 }), -0.1);
        assert!((v - (0.1 + 0.2 * (30f64 * std::f64::consts::PI / 360.0).tan())).abs() < 1e-12);
        assert_eq!(cut_width(&json!({ "type": "vbit", "diameter": 1, "angle": 90, "tipDia": 0 }), 5.0), 1.0);
        // ohne Spitzen-Ø (undefined im Fenster) keine Zahl
        assert!(cut_width(&json!({ "type": "chamfer", "diameter": 1, "angle": 90 }), 0.1).is_nan());
        assert_eq!(call(&[json!("cutWidth"), json!({ "type": "countersink", "diameter": 6, "angle": 90 }), json!(0.1)]), json!("NaN"));
        assert_eq!(call(&[json!("looksLikeGerber"), json!("%MOMM*%")]), json!(true));
    }

    /// Solder mask and lettering of the usual programs, by their file function and by their names
    #[test]
    fn mask_and_lettering_files_are_recognised() {
        for (name, func, want) in [
            ("demo-F_Mask.gbr", "Soldermask,Top", "maskTop"),
            ("x.gbr", "Soldermask,Bot", "maskBottom"),
            ("x.gbr", "Legend,Top", "silkTop"),
            ("x.gbr", "Legend,Bot", "silkBottom"),
            ("x.gbr", "Paste,Top", "ignore"),
            ("x.gbr", "Drillmap", "ignore"),
            ("desktop-F_Mask.gbr", "", "maskTop"),
            ("desktop-B.Mask.gbr", "", "maskBottom"),
            ("demo-F_SilkS.gbr", "", "silkTop"),
            ("demo-B_Silkscreen.gbr", "", "silkBottom"),
            ("demo-F_Paste.gbr", "", "ignore"),
            ("out/Gerber_TopSolderMaskLayer.GTS", "", "maskTop"),
            ("Gerber_BottomSilkscreenLayer.GBO", "", "silkBottom"),
            ("board.stc", "", "maskTop"),
            ("board.pls", "", "silkBottom"),
            ("solderstop_mask_bottom.gbr", "", "maskBottom"),
            ("bottom_stopmask.gbr", "", "maskBottom"),
            ("robot_top_silk.gbr", "", "silkTop"),
            ("soldermask.gbr", "", "ignore"),
            ("demo-F_Cu.gbr", "", "ignore"),
        ] {
            assert_eq!(guess_more(name, func), want, "{name} {func}");
            // the role these files had before: none
            if want != "ignore" {
                assert_eq!(guess_role(name, func), "ignore", "{name} {func}");
            }
        }
    }

    /// Strokes that go on from each other are one line, a ring is closed, and the frame of the drawing stays out
    #[test]
    fn lettering_becomes_lines() {
        let s = |a: Pt, b: Pt| json!({ "k": "stroke", "dark": true, "a": a, "b": b, "r": 0.06 });
        let bx = json!({ "x0": 0, "y0": 0, "x1": 20, "y1": 10 });
        let objs = [s([1.0, 1.0], [1.0, 3.0]), s([1.0, 3.0], [2.0, 3.0]), s([4.0, 1.0], [5.0, 1.0]), s([5.0, 1.0], [5.0, 2.0]), s([5.0, 2.0], [4.0, 1.0]), s([-30.0, -20.0], [200.0, -20.0]),
            s([8.0, 8.0], [8.0, 8.0]), json!({ "k": "poly", "dark": true, "p": [[10, 1], [12, 1], [12, 2]] }), json!({ "k": "stroke", "dark": false, "a": [1, 5], "b": [2, 5], "r": 1 })];
        let got = silk_paths(&objs, &bx, 1.0);
        let short: Vec<(usize, bool)> = got.as_array().unwrap().iter().map(|l| (l["pts"].as_array().unwrap().len(), l["closed"] == json!(true))).collect();
        assert_eq!(short, [(3, false), (3, true), (3, true)], "{got}");
    }

    #[test]
    fn same_pcbjob_as_pinned() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/pcbjob-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 1000, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for (c, want) in &cases {
            if let Some(d) = exact_diff(&call(c), want, "") {
                bad.push(format!("{}: {d}", serde_json::to_string(c).unwrap().chars().take(200).collect::<String>()));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
    }
}
