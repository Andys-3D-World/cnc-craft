//! REIHENFOLGE DER WERKZEUGE VON HAND (Issue 20) – Zeilen in „Werkzeuge im Auftrag“ ziehen. Gemerkt am Bett der
//! Projektdatei (`toolOrder`, Kennungen; "" = Formen ohne Werkzeug); ohne Eintrag gilt die Ordnung wie immer.
//! Gerechnet wird in millgcode.rs und toolgroups.rs: Gewinde bleiben am Schluss, Taschen unter einer Starthöhe kommen
//! zuerst, und Restmaterial folgt seinem Werkzeug – auch dann.
use crate::project::Project;
use serde_json::{json, Value};

pub const KEY: &str = "toolOrder";

/// Gemerkte Kennungen des aktiven Bettes
pub fn load(p: &Project) -> Vec<String> {
    let list = p.bed_entry(p.active).and_then(|b| b.get(KEY)).and_then(Value::as_array);
    list.map(|l| l.iter().take(500).filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

pub fn store(p: &mut Project, ids: &[String]) {
    p.set_bed_field(p.active, KEY, (!ids.is_empty()).then(|| json!(ids)));
}

/// Zeile `from` vor die Zeile `to` ziehen (`to` = Anzahl: ans Ende): Werkzeuge in der neuen Reihenfolge, jedes einmal.
/// Ein Werkzeug kann in mehreren Zeilen stehen (innen, nach dem Restmaterial außen) – es zieht mit allen um
pub fn moved(rows: &[Option<usize>], from: usize, to: usize) -> Vec<Option<usize>> {
    let Some(&tool) = rows.get(from) else { return vec![] };
    let mut out: Vec<Option<usize>> = vec![];
    let mut put = |t: Option<usize>| {
        if !out.contains(&t) {
            out.push(t);
        }
    };
    for (i, t) in rows.iter().enumerate() {
        if i == to {
            put(tool);
        }
        if *t != tool {
            put(*t);
        }
    }
    put(tool);
    out
}

/// Teile werden ausgeschnitten, bevor alle anderen Werkzeuge fertig sind? `cuts` = schneidet diese Zeile aus?
pub fn loose_parts(cuts: &[bool]) -> bool {
    cuts.iter().position(|c| *c).is_some_and(|i| cuts[i..].iter().any(|c| !c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_move() {
        let r = [Some(2), Some(0), None, Some(1)];
        assert_eq!(moved(&r, 3, 0), [Some(1), Some(2), Some(0), None]);
        assert_eq!(moved(&r, 0, 4), [Some(0), None, Some(1), Some(2)]);
        assert_eq!(moved(&r, 1, 1), r);
        assert_eq!(moved(&r, 1, 2), r);
        assert_eq!(moved(&r, 9, 0), []);
        // the same tool in two rows (inside, rest with another tool, then cutting out)
        assert_eq!(moved(&[Some(0), Some(1), Some(0), Some(2)], 3, 0), [Some(2), Some(0), Some(1)]);
        assert_eq!(moved(&[Some(0), Some(1), Some(0), Some(2)], 0, 4), [Some(1), Some(2), Some(0)]);
    }

    #[test]
    fn warns_when_parts_come_loose_early() {
        assert!(!loose_parts(&[false, false, true]));
        assert!(!loose_parts(&[true, true]));
        assert!(loose_parts(&[true, false]));
        assert!(!loose_parts(&[]));
    }

    #[test]
    fn kept_in_the_project() {
        let mut p = Project::parse(r#"{"format":"cnc-craft-project","machineMode":"mill","shapes":[]}"#).ok().unwrap();
        assert!(load(&p).is_empty());
        store(&mut p, &["t2".into(), "".into()]);
        assert_eq!(load(&p), ["t2", ""]);
        store(&mut p, &[]);
        assert!(load(&p).is_empty());
        assert!(p.bed_entry(p.active).is_none_or(|b| b.get(KEY).is_none()));
    }
}
