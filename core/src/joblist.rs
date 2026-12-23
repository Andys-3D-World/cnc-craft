//! AUFTRAGSLISTE: Aufträge, die nacheinander dran sind, mit Stückzahl. Nur die Liste, ohne Fenster und Dateien
//! (native/src/joblistui.rs). Sie lädt und startet nichts von selbst: jeden Start drückt der Mensch an der Maschine.

use serde::{Deserialize, Serialize};

/// so viele Aufträge passen in die Liste, so oft lässt sich einer wiederholen
pub const MOST: usize = 200;
pub const MOST_TIMES: u32 = 999;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Entry {
    pub id: u64,
    pub name: String,
    /// G-Code-Datei des Nutzers; leer = eigene Kopie eines Auftrags aus der Zeichnung
    pub path: String,
    /// Maschinen-Art, für die er gemacht ist (mill, laser, plasma …); leer = unbekannt
    pub mode: String,
    pub want: u32,
    pub done: u32,
}
impl Entry {
    pub fn open(&self) -> bool {
        self.done < self.want
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct List {
    pub items: Vec<Entry>,
    last: u64,
}

impl List {
    pub fn read(text: &str) -> Option<List> {
        let mut l: List = serde_json::from_str(text).ok()?;
        l.items.truncate(MOST);
        for e in &mut l.items {
            e.want = e.want.clamp(1, MOST_TIMES);
        }
        // von Hand geändert: Nummern bleiben eindeutig
        l.last = l.items.iter().map(|e| e.id).max().unwrap_or(0).max(l.last);
        let mut seen = std::collections::BTreeSet::new();
        for e in &mut l.items {
            if e.id == 0 || !seen.insert(e.id) {
                l.last += 1;
                e.id = l.last;
                seen.insert(e.id);
            }
        }
        Some(l)
    }
    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    /// hinten anstellen → Nummer; None = Liste voll
    pub fn add(&mut self, name: &str, path: &str, mode: &str) -> Option<u64> {
        if self.items.len() >= MOST {
            return None;
        }
        self.last += 1;
        self.items.push(Entry { id: self.last, name: name.into(), path: path.into(), mode: mode.into(), want: 1, done: 0 });
        Some(self.last)
    }
    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.items.iter().find(|e| e.id == id)
    }
    pub fn get_mut(&mut self, id: u64) -> Option<&mut Entry> {
        self.items.iter_mut().find(|e| e.id == id)
    }
    pub fn remove(&mut self, id: u64) -> Option<Entry> {
        let i = self.items.iter().position(|e| e.id == id)?;
        Some(self.items.remove(i))
    }
    /// eins nach oben oder unten
    pub fn shift(&mut self, id: u64, up: bool) {
        let Some(i) = self.items.iter().position(|e| e.id == id) else { return };
        let j = if up { i.checked_sub(1) } else { Some(i + 1).filter(|j| *j < self.items.len()) };
        if let Some(j) = j {
            self.items.swap(i, j);
        }
    }
    /// der nächste, der noch nicht fertig ist
    pub fn next(&self) -> Option<&Entry> {
        self.items.iter().find(|e| e.open())
    }
    /// ein Durchgang ist fertig; mehr als gewünscht zählt die Stückzahl mit hoch
    pub fn count(&mut self, id: u64) {
        if let Some(e) = self.get_mut(id) {
            e.done = (e.done + 1).min(MOST_TIMES);
            e.want = e.want.max(e.done);
        }
    }
    /// fertige herausnehmen
    pub fn clear_done(&mut self) -> Vec<Entry> {
        let (open, done) = std::mem::take(&mut self.items).into_iter().partition(Entry::open);
        self.items = open;
        done
    }
}

/// Schaut zu, wann der geladene Auftrag aus der Liste fertig ist. Zählt nur, wenn genau dieses Laden gestartet wurde
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watch {
    pub entry: u64,
    /// Kennung des Ladens (run::Loaded) und Platz der Maschine
    pub job: u64,
    pub slot: usize,
    /// Zähler der fertigen Aufträge dieser Maschine beim letzten Blick
    pub finished: u64,
}
impl Watch {
    /// `started` = Kennung des zuletzt gestarteten Auftrags, `finished` = Zähler der Maschine; true = ein Durchgang fertig
    pub fn look(&mut self, started: Option<u64>, finished: u64) -> bool {
        let new = finished > self.finished;
        self.finished = finished;
        new && started == Some(self.job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> List {
        let mut l = List::default();
        for n in ["a", "b", "c"] {
            l.add(n, "", "mill").unwrap();
        }
        l
    }
    fn names(l: &List) -> String {
        l.items.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn order_and_the_next_one() {
        let mut l = three();
        assert_eq!(l.next().unwrap().name, "a");
        l.shift(3, true);
        l.shift(1, true);
        l.shift(2, false);
        assert_eq!(names(&l), "acb");
        // a zweimal: erst danach kommt c
        l.get_mut(1).unwrap().want = 2;
        l.count(1);
        assert_eq!(l.next().unwrap().name, "a");
        l.count(1);
        assert_eq!(l.next().unwrap().name, "c");
        assert_eq!(l.clear_done().len(), 1);
        assert_eq!(names(&l), "cb");
        // noch einmal gelaufen, obwohl fertig: 2 von 2, nicht 2 von 1
        l.count(3);
        l.count(3);
        assert_eq!((l.get(3).unwrap().done, l.get(3).unwrap().want), (2, 2));
        assert_eq!(l.remove(3).unwrap().name, "c");
        assert!(l.remove(3).is_none());
    }

    #[test]
    fn stored_lists_are_checked() {
        let mut l = three();
        l.remove(3);
        let mut back = List::read(&l.text()).unwrap();
        assert_eq!(back, l);
        // Nummern werden nie ein zweites Mal vergeben (die Kopie heißt danach)
        assert_eq!(back.add("d", "", ""), Some(4));
        let odd = List::read(r#"{"items":[{"name":"x","want":0},{"id":7,"name":"y","want":5000},{"id":7,"name":"z"}]}"#).unwrap();
        let ids: std::collections::BTreeSet<u64> = odd.items.iter().map(|e| e.id).collect();
        assert_eq!((ids.len(), ids.contains(&0)), (3, false));
        assert_eq!(odd.items.iter().map(|e| e.want).collect::<Vec<_>>(), [1, 999, 1]);
        assert!(List::read("nix").is_none());
    }

    #[test]
    fn only_the_started_job_counts() {
        let mut w = Watch { entry: 1, job: 5, slot: 0, finished: 3 };
        assert!(!w.look(Some(5), 3));
        assert!(w.look(Some(5), 4));
        assert!(!w.look(Some(5), 4));
        // ein anderer Auftrag wurde fertig
        assert!(!w.look(Some(6), 5));
        assert!(!w.look(None, 6));
    }
}
