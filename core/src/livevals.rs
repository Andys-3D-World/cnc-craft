//! WERTE AUS DEM AUFTRAG – nur die Rechnung: Wer während eines Auftrags Vorschub oder Leistung verstellt (Overrides), hat
//! gefunden, was besser passt. `Watch` schaut mit und merkt sich je Abschnitt (Laser-Ebene, Fräser, Plasma-Schnitt), welche
//! Prozente zuletzt galten. Danach fragt das Fenster (native/src/livewin.rs), ob sie gespeichert werden sollen.
//! Hier wird nie etwas an eine Maschine geschickt.
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Layer,
    Tool,
    Cut,
}

/// Abschnitt des Programms: ab Zeile `from` gilt dieser Eintrag der Bibliothek. `id` leer = keiner davon
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub from: usize,
    pub kind: Kind,
    pub id: String,
    /// der Eintrag, wie er beim Start war
    pub item: Value,
}

/// kürzer galt ein Wert nicht lange genug (Sekunden)
const LEAST: f64 = 3.0;
/// länger liegen zwei Blicke nie auseinander (Rechner schlief)
const GAP: f64 = 10.0;

/// Vorschub und Leistung/Drehzahl in Prozent
pub type Pct = [f64; 2];

#[derive(Default, Clone, Debug)]
pub struct Watch {
    parts: Vec<Part>,
    time: Option<f64>,
    /// je Abschnitt (Stelle in `parts` des ersten mit dieser Kennung): Sekunden je Einstellung und die letzte
    seen: BTreeMap<usize, (Vec<(Pct, f64)>, Pct)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub kind: Kind,
    pub id: String,
    pub item: Value,
    pub pct: Pct,
    /// so lange galt der letzte Wert, als Anteil an der Zeit dieses Abschnitts (0 … 1)
    pub share: f64,
}

impl Watch {
    pub fn new(parts: Vec<Part>) -> Watch {
        Watch { parts, ..Default::default() }
    }

    /// Ein Blick zur Zeit `now` (Sekunden): Zeile, fährt sie gerade, Prozente
    pub fn look(&mut self, now: f64, line: usize, moving: bool, pct: Pct) {
        let gap = (now - self.time.replace(now).unwrap_or(now)).clamp(0.0, GAP);
        if !moving || gap <= 0.0 || !pct.iter().all(|p| p.is_finite() && *p > 0.0) {
            return;
        }
        let Some(p) = self.parts.iter().rev().find(|p| p.from <= line).filter(|p| !p.id.is_empty()) else { return };
        let first = self.parts.iter().position(|q| q.kind == p.kind && q.id == p.id).unwrap_or(0);
        let e = self.seen.entry(first).or_insert_with(|| (vec![], pct));
        e.1 = pct;
        match e.0.iter_mut().find(|x| x.0 == pct) {
            Some(x) => x.1 += gap,
            None => e.0.push((pct, gap)),
        }
    }

    /// Was zuletzt verstellt war. Wer nur für eine Stelle langsamer gemacht und dann zurückgestellt hat, wird nicht gefragt
    pub fn wants(&self) -> Vec<Want> {
        self.seen
            .iter()
            .filter_map(|(i, (l, last))| {
                let secs = l.iter().find(|x| x.0 == *last)?.1;
                let all: f64 = l.iter().map(|x| x.1).sum();
                let p = &self.parts[*i];
                (*last != [100.0, 100.0] && secs >= LEAST).then(|| Want { kind: p.kind, id: p.id.clone(), item: p.item.clone(), pct: *last, share: secs / all })
            })
            .filter(|w| !changes(w).is_empty())
            .collect()
    }
}

/// Zahl, wie man sie einstellen würde: ab 1000 auf 10, ab 100 auf 5, darunter ganze, unter 10 mit einer Stelle
fn neat(v: f64) -> f64 {
    let step = if v >= 1000.0 {
        10.0
    } else if v >= 100.0 {
        5.0
    } else if v >= 10.0 {
        1.0
    } else {
        0.1
    };
    let k = 1.0 / step;
    if step < 1.0 {
        (v * k).round() / k
    } else {
        (v / step).round() * step
    }
}

/// Felder der Bibliothek, die sich ändern: (Feld, alt, neu)
pub fn changes(w: &Want) -> Vec<(&'static str, f64, f64)> {
    let (feed, power): (&[&'static str], &[&'static str]) = match w.kind {
        Kind::Layer => (&["speed", "fillSpeed"], &["power", "fillPower"]),
        Kind::Tool => (&["feedrate", "plungeFeed"], &["rpm"]),
        // die Stromstärke stellt man am Gerät ein
        Kind::Cut => (&["speed"], &[]),
    };
    // eigene Werte fürs Füllen zählen nur, wenn die Ebene beides macht
    let both = w.item["mode"] == "fill+line";
    let mut out = vec![];
    for (keys, pct) in [(feed, w.pct[0]), (power, w.pct[1])] {
        for k in keys.iter().filter(|k| both || !k.starts_with("fill")) {
            let Some(old) = w.item[*k].as_f64().filter(|v| *v > 0.0) else { continue };
            let mut new = neat(old * pct / 100.0);
            if w.kind == Kind::Layer && k.to_lowercase().ends_with("power") {
                new = new.min(100.0);
            }
            if new > 0.0 && (new - old).abs() > 1e-9 {
                out.push((*k, old, new));
            }
        }
    }
    out
}

/// Der Eintrag ist noch so wie beim Start: Sonst hat ihn jemand während des Auftrags geändert, und die Prozente passen nicht mehr
pub fn same(w: &Want, now: &Value) -> bool {
    changes(w).iter().all(|(k, old, _)| now[*k].as_f64() == Some(*old))
}

/// Abschnitte aus den Überschriften der Ebenen und Schnitte: `marks` = (Zeile, Überschrift) aus dem Programm, `heads` =
/// (Überschrift, Stelle in `items`). Passt derselbe Text auf zwei Einträge, weiß niemand, welcher gemeint ist. Eine
/// Überschrift ohne Eintrag (eigene Werte einer Form) beendet den Abschnitt davor
pub fn by_heads(marks: &[(usize, String)], heads: &[(String, usize)], kind: Kind, items: &[Value]) -> Vec<Part> {
    marks
        .iter()
        .map(|(from, t)| {
            let mut hit = heads.iter().filter(|h| h.0 == *t).map(|h| h.1);
            let one = hit.next().filter(|k| hit.all(|o| o == *k));
            let item = one.map_or(Value::Null, |k| items[k].clone());
            Part { from: *from, kind, id: item["id"].as_str().unwrap_or("").to_string(), item }
        })
        .collect()
}

/// Kommt der Vorschub des Fräsers im Abschnitt wirklich vor? (Formen können eigene Schnittwerte haben)
pub fn has_feed(lines: &[String], feed: f64) -> bool {
    lines.iter().any(|l| {
        let code = l.split('(').next().unwrap_or("");
        code.split('F').skip(1).any(|f| {
            let n: String = f.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            n.parse::<f64>().is_ok_and(|v| (v - feed).abs() < 0.51)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layer(id: &str, p: f64, f: f64) -> Value {
        json!({ "id": id, "mode": "line", "power": p, "speed": f, "fillPower": p, "fillSpeed": f })
    }
    fn part(from: usize, id: &str, p: f64, f: f64) -> Part {
        Part { from, kind: Kind::Layer, id: id.into(), item: layer(id, p, f) }
    }

    #[test]
    fn the_last_setting_of_each_layer_counts() {
        let mut w = Watch::new(vec![part(5, "a", 50.0, 1000.0), part(20, "b", 80.0, 300.0), part(40, "a", 50.0, 1000.0)]);
        let mut t = 0.0;
        let mut go = |w: &mut Watch, line: usize, secs: usize, moving: bool, pct: Pct| {
            for _ in 0..secs {
                t += 1.0;
                w.look(t, line, moving, pct);
            }
        };
        go(&mut w, 0, 5, true, [80.0, 100.0]); // vor der ersten Ebene
        go(&mut w, 6, 10, true, [100.0, 100.0]);
        go(&mut w, 8, 10, true, [80.0, 110.0]);
        go(&mut w, 8, 50, false, [20.0, 20.0]); // Pause zählt nicht
        go(&mut w, 25, 20, true, [50.0, 100.0]);
        go(&mut w, 30, 10, true, [100.0, 100.0]); // zurückgestellt
        go(&mut w, 41, 20, true, [80.0, 110.0]);
        let l = w.wants();
        assert_eq!(l.iter().map(|x| (x.id.as_str(), x.pct)).collect::<Vec<_>>(), [("a", [80.0, 110.0])]);
        assert!((l[0].share - 30.0 / 40.0).abs() < 1e-9, "{}", l[0].share);
        // 1000 · 0,8 und 50 · 1,1; die Werte fürs Füllen bleiben, die Ebene füllt nicht
        assert_eq!(changes(&l[0]), [("speed", 1000.0, 800.0), ("power", 50.0, 55.0)]);
        assert!(same(&l[0], &layer("a", 50.0, 1000.0)) && !same(&l[0], &layer("a", 50.0, 900.0)));
        // nur ganz kurz verstellt
        let mut w = Watch::new(vec![part(0, "a", 50.0, 1000.0)]);
        for i in 0..3 {
            w.look(i as f64, 1, true, [70.0, 100.0]);
        }
        assert!(w.wants().is_empty());
    }

    #[test]
    fn new_values_are_neat_and_stay_in_range() {
        let w = |kind, item: Value, pct| Want { kind, id: "x".into(), item, pct, share: 1.0 };
        let both = json!({ "mode": "fill+line", "power": 90, "speed": 333, "fillPower": 4, "fillSpeed": 6000 });
        assert_eq!(changes(&w(Kind::Layer, both, [110.0, 120.0])), [("speed", 333.0, 365.0), ("fillSpeed", 6000.0, 6600.0), ("power", 90.0, 100.0), ("fillPower", 4.0, 4.8)]);
        let tool = json!({ "feedrate": 1200, "plungeFeed": 300, "rpm": 18000 });
        assert_eq!(changes(&w(Kind::Tool, tool, [70.0, 90.0])), [("feedrate", 1200.0, 840.0), ("plungeFeed", 300.0, 210.0), ("rpm", 18000.0, 16200.0)]);
        // Plasma: nur der Vorschub
        assert_eq!(changes(&w(Kind::Cut, json!({ "speed": 2500 }), [90.0, 80.0])), [("speed", 2500.0, 2250.0)]);
        // schon bei 100 %: mehr geht nicht
        assert_eq!(changes(&w(Kind::Layer, layer("x", 100.0, 500.0), [100.0, 150.0])), []);
    }

    #[test]
    fn headings_find_their_layer() {
        let items = [layer("a", 1.0, 1.0), layer("b", 1.0, 1.0), layer("c", 1.0, 1.0), layer("d", 1.0, 1.0)];
        let h = [("Ebene 1: A", 0), ("Ebene 2: B", 1), ("Ebene 3: C", 2), ("Ebene 3: C", 3)].map(|(t, i)| (t.to_string(), i));
        let m = [(1, "Ebene 1: A"), (3, "Ebene 2: B"), (4, "Ebene 3: C"), (9, "Ebene 4: eigene Werte"), (12, "Ebene 1: A")].map(|(n, t)| (n, t.to_string()));
        let p = by_heads(&m, &h, Kind::Layer, &items);
        assert_eq!(p.iter().map(|p| (p.from, p.id.as_str())).collect::<Vec<_>>(), [(1, "a"), (3, "b"), (4, ""), (9, ""), (12, "a")]);
        // unklar, welche Ebene: es wird auch nichts der vorigen zugerechnet
        let mut w = Watch::new(p);
        (0..20).for_each(|i| w.look(i as f64, 9, true, [50.0, 100.0]));
        assert!(w.wants().is_empty());
    }

    #[test]
    fn the_feed_must_be_in_the_program() {
        let l: Vec<String> = ["G1 Z-1 F300 (F1200)", "G1 X5F900.0"].map(String::from).to_vec();
        assert!(has_feed(&l, 300.0) && has_feed(&l, 900.0) && !has_feed(&l, 1200.0));
    }
}
