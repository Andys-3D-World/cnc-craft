//! G-CODE BEARBEITEN IN DER SIMULATION (ohne Oberfläche) – die Rechnung hinter „✏️ Bearbeiten“ des Simulations-Reiters
//! der App (enter_edit … apply_edit in src-ui/simw.rs, jr_floor/jr_patch in src-ui/jobrun.rs, SNIPPETS in
//! src/sim/examples.ts). Die App rechnet das im Fenster mit JS-Feldern; hier dieselben Schritte mit Rust-Listen.
//!
//! Regeln wie in der App:
//! - Entwurf mit Rückgängig/Wiederholen (höchstens 200 Schritte), ändern, löschen, einfügen (leer, Pause, Vorschub,
//!   1 s warten, Bausteine). Eine leer gelassene Zeile fällt weg.
//! - Läuft der Job, sind alle Zeilen vor der „Grenze“ gesperrt (gesendet oder gleich dran, `PATCH_MARGIN` dahinter):
//!   weder ändern, löschen, davor einfügen noch über Rückgängig zurückholen. Ist die Grenze unbekannt (Höhenkarte,
//!   SD-Karte, keine GRBL-Familie, Job hält an), ist alles gesperrt (`LOCKED_ALL`).
//! - Ändern eines laufenden Jobs geht nur als ein zusammenhängendes Stück (`patch_plan`); die Maschine (machine.rs
//!   `patch_job`) prüft die Grenze beim Einsetzen noch einmal.
//!
//! Das Probestück zeigt in der Simulation den ganzen Text (auch reine Kommentarzeilen), der Job hat nur die Zeilen mit
//! Befehl (run::job_lines) – `sim_floor` rechnet die Grenze des Jobs in Zeilen der Liste um.
use crate::run::has_command;

/// so viele Schritte merkt sich Rückgängig (change in simw.rs)
pub const MAX_UNDO: usize = 200;
/// Grenze, wenn ein laufender Job hier gar nicht geändert werden kann (in der App ∞)
pub const LOCKED_ALL: usize = usize::MAX;

/// Bausteine zum Einfügen. Zahlen sind Platzhalter: nach dem Einfügen prüfen
pub const SNIPPETS: [(&str, &[&str]); 6] = [
    ("head", &["G21 G90 G17", "G0 Z5", "M3 S12000", "G4 P3"]),
    ("lift", &["G0 Z5"]),
    ("tool", &["G0 Z20", "M5", "M6 T2", "M3 S12000", "G4 P3"]),
    ("drill", &["G98 G81 X0 Y0 Z-5 R2 F100", "X20", "G80"]),
    ("circle", &["G1 X10 Y0 F500", "G2 X10 Y0 I-10 J0"]),
    ("end", &["G0 Z5", "M5", "G0 X0 Y0", "M30"]),
];

/// Meldung an die Oberfläche
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    /// sim.ed.err.locked
    Locked,
    /// sim.ed.feedHint (nur bei einem laufenden Job)
    FeedHint,
}

/// Was „＋ Einfügen…“ einsetzt
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insert<'a> {
    /// leere Zeile, Eingabefeld geht auf
    Blank,
    /// `M0 (<Text>)` – Text schon für einen G-Code-Kommentar bereinigt (ascii)
    Pause(&'a str),
    /// `F<letzter Vorschub>`, Eingabefeld geht auf
    Feed,
    /// `G4 P1`
    Dwell,
    /// Baustein aus SNIPPETS (Kennung)
    Snippet(&'a str),
}

/// erste Stelle, an der sich zwei Zeilen-Listen unterscheiden (None = gleich; first_diff in simw.rs)
pub fn first_diff(a: &[String], b: &[String]) -> Option<usize> {
    let mut i = 0;
    while i < a.len() && i < b.len() && a[i] == b[i] {
        i += 1;
    }
    (i != a.len() || i != b.len()).then_some(i)
}

/// `F` und Zahl, sonst nichts (Hinweis auf den Vorschub-Override; /^F\s*[\d.]+$/i)
pub fn is_feed_only(v: &str) -> bool {
    let b = v.as_bytes();
    if b.is_empty() || !b[0].eq_ignore_ascii_case(&b'F') {
        return false;
    }
    let mut i = 1;
    while i < b.len() && (b[i] as char).is_whitespace() {
        i += 1;
    }
    i < b.len() && b[i..].iter().all(|c| c.is_ascii_digit() || *c == b'.')
}

/// Text aus dem Eingabefeld: Zeilenumbrüche werden Leerzeichen, außen getrimmt (close_input in simw.rs)
pub fn clean_input(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut in_break = false;
    for c in v.chars() {
        if c == '\r' || c == '\n' {
            if !in_break {
                out.push(' ');
            }
            in_break = true;
        } else {
            out.push(c);
            in_break = false;
        }
    }
    out.trim().to_string()
}

/// Kommentare weg wie `.replace(/\([^)]*\)/g, "").replace(/;.*$/, "")`
fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        match rest[open..].find(')') {
            Some(close) => {
                out.push_str(&rest[..open]);
                rest = &rest[open + close + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    match out.find(';') {
        Some(k) => out[..k].to_string(),
        None => out,
    }
}

/// erstes `F<Zahl>` einer Zeile (/F\s*([\d.]+)/i), als Text
fn feed_word(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    for (i, c) in b.iter().enumerate() {
        if !c.eq_ignore_ascii_case(&b'F') {
            continue;
        }
        let mut j = i + 1;
        while j < b.len() && (b[j] as char).is_whitespace() {
            j += 1;
        }
        let d = j;
        while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
            j += 1;
        }
        if j > d {
            return Some(&s[d..j]);
        }
    }
    None
}

/// Grenze des Jobs (Zeile des Jobs) in Zeilen der Liste: alles vor der `job_floor`-ten Befehlszeile ist gesperrt,
/// auch reine Kommentarzeilen dazwischen. Ab der letzten Befehlszeile: alles gesperrt
pub fn sim_floor(lines: &[String], job_floor: Option<usize>) -> usize {
    let Some(f) = job_floor else { return LOCKED_ALL };
    if f == 0 {
        return 0;
    }
    let mut n = 0;
    for (i, l) in lines.iter().enumerate() {
        if has_command(l) {
            n += 1;
            if n == f {
                // die letzte Befehlszeile: nichts mehr änderbar
                return if lines[i + 1..].iter().any(|l| has_command(l)) { i + 1 } else { lines.len() };
            }
        }
    }
    lines.len()
}

/// Erste Zeile des Jobs, die noch geändert werden darf (jr_floor in src-ui/jobrun.rs, Teil an der Maschine):
/// `total` Zeilen des Jobs, `sent` bisher gesendet, `origin` = Zeile des Jobs zu jeder gesendeten Zeile (Fortsetzen).
/// None = geht nicht (beim Fortsetzen ist nur der 1:1-Rest am Ende änderbar, und den gibt es nicht)
pub fn floor_of(total: usize, sent: usize, origin: Option<&[usize]>) -> Option<usize> {
    let sent_floor = sent + crate::machine::PATCH_MARGIN;
    let Some(o) = origin else { return Some(total.min(sent_floor)) };
    let ol = o.len() as i64;
    let off = ol - total as i64;
    let mut tail = ol;
    while tail > 0 && o[(tail - 1) as usize] as i64 == tail - 1 - off {
        tail -= 1;
    }
    if tail == ol {
        return None;
    }
    let f = (sent_floor as i64).max(tail) - off;
    Some((total as i64).min(f).max(0) as usize)
}

/// Eine zusammenhängende Änderung zwischen alten und neuen Zeilen des Jobs (jr_patch): (ab Zeile, so viele weg, neue).
/// None = nichts geändert
pub fn patch_plan(old: &[String], next: &[String]) -> Option<(usize, usize, Vec<String>)> {
    let mut a = 0;
    while a < old.len() && a < next.len() && old[a] == next[a] {
        a += 1;
    }
    let mut b = 0;
    while b < old.len() - a && b < next.len() - a && old[old.len() - 1 - b] == next[next.len() - 1 - b] {
        b += 1;
    }
    let del = old.len() - a - b;
    let ins = next[a..next.len() - b].to_vec();
    (del > 0 || !ins.is_empty()).then_some((a, del, ins))
}

/// Gesendete Zeilen → Zeile des Jobs nach einer Änderung (jr_patch, Fortsetzen): Vorspann bleibt, ab `a + off` 1:1
pub fn patched_origin(o: &[usize], from: usize, a: usize, next_len: usize) -> Vec<usize> {
    let mut head = o[..from.min(o.len())].to_vec();
    head.extend(a..next_len);
    head
}

/// Sprungmarken nach einer Änderung verschieben (jr_patch: marks)
pub fn shift_marks(marks: &[(usize, String)], a: usize, del: usize, ins: usize, total: usize) -> Vec<(usize, String)> {
    marks
        .iter()
        .map(|(l, n)| (if *l >= a + del { l + ins - del } else { *l }, n.clone()))
        .filter(|(l, _)| *l < total)
        .collect()
}

/// Entwurf im Bearbeiten-Modus
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    /// Text beim Öffnen (zum Vergleichen und Verwerfen)
    pub base: Vec<String>,
    pub draft: Vec<String>,
    pub undo: Vec<Vec<String>>,
    pub redo: Vec<Vec<String>>,
    /// ausgewählte Zeile
    pub sel: Option<usize>,
    /// beim Öffnen lief der Job (Grenze gilt); wird beim Job-Ende false
    pub live: bool,
    /// zählt jede Änderung des Entwurfs (die Oberfläche liest dann neu)
    pub rev: u64,
}

impl Editor {
    pub fn new(lines: Vec<String>, sel: Option<usize>, live: bool) -> Self {
        Editor { base: lines.clone(), draft: lines, undo: Vec::new(), redo: Vec::new(), sel, live, rev: 0 }
    }

    pub fn changed(&self) -> bool {
        first_diff(&self.draft, &self.base).is_some()
    }

    /// „Übernehmen“ ist grau, wenn nichts geändert und nichts rückgängig zu machen ist
    pub fn can_apply(&self) -> bool {
        !self.undo.is_empty() || self.changed()
    }

    /// neuen Entwurf setzen, Auswahl höchstens auf die letzte Zeile (set_draft)
    fn set_draft(&mut self, next: Vec<String>, sel: Option<usize>) {
        let n = next.len();
        self.rev += 1;
        self.draft = next;
        self.sel = sel.filter(|_| n > 0).map(|s| s.min(n - 1));
    }

    /// Änderung mit Rückgängig (change)
    fn change(&mut self, next: Vec<String>, sel: Option<usize>) {
        self.undo.push(std::mem::take(&mut self.draft));
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.set_draft(next, sel);
    }

    /// Zeile gesperrt? (locked_msg)
    pub fn check(&self, line: usize, floor: usize) -> Result<(), Msg> {
        if line < floor {
            Err(Msg::Locked)
        } else {
            Ok(())
        }
    }

    /// Rückgängig (back) bzw. Wiederholen. Ok(false) = nichts da. Gesperrte Zeilen kommen auch so nicht zurück
    pub fn undo_redo(&mut self, back: bool, floor: usize) -> Result<bool, Msg> {
        let from = if back { &mut self.undo } else { &mut self.redo };
        let Some(prev) = from.pop() else { return Ok(false) };
        if first_diff(&prev, &self.draft).is_some_and(|d| d < floor) {
            from.push(prev);
            return Err(Msg::Locked);
        }
        let d = std::mem::take(&mut self.draft);
        if back { &mut self.redo } else { &mut self.undo }.push(d);
        let sel = self.sel;
        self.set_draft(prev, sel);
        Ok(true)
    }

    /// ausgewählte Zeile löschen (delete_selected). Ok(false) = keine Auswahl
    pub fn delete_selected(&mut self, floor: usize) -> Result<bool, Msg> {
        let Some(sel) = self.sel.filter(|s| *s < self.draft.len()) else { return Ok(false) };
        self.check(sel, floor)?;
        let mut next = self.draft.clone();
        next.remove(sel);
        self.change(next, Some(sel));
        Ok(true)
    }

    /// Zeile(n) nach der ausgewählten einfügen (ohne Auswahl: am Ende). Gibt die neue Zeile zurück und ob das Eingabefeld
    /// dort aufgehen soll (leer, Vorschub)
    pub fn insert(&mut self, kind: Insert, floor: usize) -> Result<(usize, bool), Msg> {
        let at = self.sel.map_or(self.draft.len(), |s| s + 1);
        self.check(at, floor)?;
        let add: Vec<String> = match kind {
            Insert::Snippet(id) => match SNIPPETS.iter().find(|(k, _)| *k == id) {
                Some((_, l)) => l.iter().map(|s| s.to_string()).collect(),
                None => return Ok((at, false)),
            },
            Insert::Pause(txt) => vec![format!("M0 ({txt})")],
            Insert::Dwell => vec!["G4 P1".into()],
            Insert::Feed => vec![format!("F{}", crate::jsmath::js_num(self.guess_feed(at)))],
            Insert::Blank => vec![String::new()],
        };
        let mut next = self.draft[..at].to_vec();
        next.extend(add);
        next.extend_from_slice(&self.draft[at..]);
        self.change(next, Some(at));
        Ok((at, matches!(kind, Insert::Blank | Insert::Feed)))
    }

    /// Vorschub an dieser Stelle (letztes F davor), gerundet; ohne: 1000 (guess_feed)
    pub fn guess_feed(&self, at: usize) -> f64 {
        for l in self.draft[..at.min(self.draft.len())].iter().rev() {
            if let Some(f) = feed_word(&strip_comments(l)) {
                return crate::jsmath::js_round(crate::importdxf::parse_float(f));
            }
        }
        1000.0
    }

    /// Eingabefeld schließen und Text übernehmen (close_input mit commit): leer = Zeile weg
    pub fn commit(&mut self, row: usize, text: &str, floor: usize) -> Option<Msg> {
        if row >= self.draft.len() || row < floor {
            return None;
        }
        let v = clean_input(text);
        let mut next = self.draft.clone();
        if v != self.draft[row] {
            if v.is_empty() {
                next.remove(row);
            } else {
                next[row] = v.clone();
            }
            let n = next.len();
            self.change(next, n.checked_sub(1).map(|m| row.min(m)));
            if self.live && is_feed_only(&v) {
                return Some(Msg::FeedHint);
            }
        } else if v.is_empty() {
            // neu eingefügte, leer gelassene Zeile wieder weg
            next.remove(row);
            let n = next.len();
            self.change(next, n.checked_sub(1).map(|m| row.min(m)));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn diff_and_plan_like_the_app() {
        assert_eq!(first_diff(&v(&["a", "b"]), &v(&["a", "b"])), None);
        assert_eq!(first_diff(&v(&["a", "b"]), &v(&["a", "c"])), Some(1));
        assert_eq!(first_diff(&v(&["a"]), &v(&["a", "c"])), Some(1));
        assert_eq!(first_diff(&v(&[]), &v(&[])), None);
        // eine zusammenhängende Änderung: gleicher Anfang, gleiches Ende
        let old = v(&["G0 Z5", "G1 X1", "G1 X2", "G1 X3", "M5"]);
        assert_eq!(patch_plan(&old, &old), None);
        assert_eq!(patch_plan(&old, &v(&["G0 Z5", "G1 X1", "G1 X9", "G1 X3", "M5"])), Some((2, 1, v(&["G1 X9"]))));
        assert_eq!(patch_plan(&old, &v(&["G0 Z5", "G1 X1", "M0", "G1 X2", "G1 X3", "M5"])), Some((2, 0, v(&["M0"]))));
        assert_eq!(patch_plan(&old, &v(&["G0 Z5", "G1 X3", "M5"])), Some((1, 2, vec![])));
        // zwei Stellen geändert: ein Stück von der ersten bis zur letzten
        assert_eq!(patch_plan(&old, &v(&["G0 Z5", "A", "G1 X2", "B", "M5"])), Some((1, 3, v(&["A", "G1 X2", "B"]))));
        // gleiche Zeilen hintereinander: Ende zählt nicht in den Anfang hinein
        assert_eq!(patch_plan(&v(&["X", "X"]), &v(&["X", "X", "X"])), Some((2, 0, v(&["X"]))));
    }

    #[test]
    fn floor_like_jr_floor() {
        // ohne Fortsetzen: gesendet + 5, höchstens alle
        assert_eq!(floor_of(100, 10, None), Some(15));
        assert_eq!(floor_of(12, 10, None), Some(12));
        // Fortsetzen ab Zeile 40 mit 3 Zeilen Vorspann: gesendet 0..3 = Vorspann, dann 40.. 1:1
        let o: Vec<usize> = [100usize, 100, 100].into_iter().chain(40..100).collect();
        assert_eq!(floor_of(100, 0, Some(&o)), Some(42)); // 5 Zeilen Abstand: Vorspann + 2 Zeilen des Rests gesperrt
        assert_eq!(floor_of(100, 20, Some(&o)), Some(62)); // 25 gesendete Zeilen → Zeile 62 des Jobs
        assert_eq!(floor_of(100, 70, Some(&o)), Some(100));
        // gar kein 1:1-Rest (z. B. nur Vorspann): geht nicht
        assert_eq!(floor_of(100, 0, Some(&[100, 100])), None);
        assert_eq!(floor_of(5, 0, Some(&[])), None);
    }

    #[test]
    fn floor_in_list_lines() {
        let l = v(&["(Kopf)", "G21", "", "G0 Z5", "(a)", "G1 X1", "G1 X2", "(Ende)"]);
        assert_eq!(sim_floor(&l, Some(0)), 0);
        assert_eq!(sim_floor(&l, None), LOCKED_ALL);
        assert_eq!(sim_floor(&l, Some(1)), 2); // nach „G21“: Leerzeile davor gesperrt, danach frei
        assert_eq!(sim_floor(&l, Some(2)), 4);
        assert_eq!(sim_floor(&l, Some(3)), 6);
        assert_eq!(sim_floor(&l, Some(4)), l.len()); // alles gesendet: auch der Kommentar dahinter
        assert_eq!(sim_floor(&l, Some(9)), l.len());
    }

    #[test]
    fn origin_and_marks_after_a_patch() {
        let o: Vec<usize> = [9usize, 9].into_iter().chain(4..9).collect(); // Vorspann 2, dann Zeilen 4..9
        // Job 9 → 10 Zeilen, geändert ab Zeile 6 (gesendet ab 2 + 6 − 4 = 4)
        assert_eq!(patched_origin(&o, 4, 6, 10), vec![9, 9, 4, 5, 6, 7, 8, 9]);
        let m = vec![(1, "a".to_string()), (5, "b".into()), (8, "c".into())];
        assert_eq!(shift_marks(&m, 4, 1, 2, 10), vec![(1, "a".into()), (6, "b".into()), (9, "c".into())]);
        // wie die App: eine Marke im gelöschten Stück bleibt stehen
        assert_eq!(shift_marks(&m, 4, 3, 0, 6), vec![(1, "a".into()), (5, "b".into()), (5, "c".into())]);
    }

    #[test]
    fn edit_steps_with_undo_and_redo() {
        let mut e = Editor::new(v(&["G0 Z5", "G1 X1 F300", "(Info) G1 X2 F 450.4 ; F99", "M5"]), Some(1), false);
        assert!(!e.can_apply());
        assert_eq!(e.delete_selected(0), Ok(true));
        assert_eq!(e.draft, v(&["G0 Z5", "(Info) G1 X2 F 450.4 ; F99", "M5"]));
        assert_eq!(e.sel, Some(1));
        assert!(e.can_apply());
        // Vorschub schlägt den letzten davor vor (Kommentare zählen nicht), gerundet
        assert_eq!(e.insert(Insert::Feed, 0), Ok((2, true)));
        assert_eq!(e.draft[2], "F450");
        assert_eq!(e.commit(2, "F500\r\n", 0), None);
        assert_eq!(e.draft[2], "F500");
        // Pause, 1 s warten, Baustein
        e.sel = Some(0);
        assert_eq!(e.insert(Insert::Pause("Pause"), 0), Ok((1, false)));
        assert_eq!(e.insert(Insert::Dwell, 0), Ok((2, false)));
        assert_eq!(e.insert(Insert::Snippet("lift"), 0), Ok((3, false)));
        assert_eq!(e.draft[..4].to_vec(), v(&["G0 Z5", "M0 (Pause)", "G4 P1", "G0 Z5"]));
        assert_eq!(e.insert(Insert::Snippet("gibtsnicht"), 0), Ok((4, false)));
        // leere Zeile, leer gelassen: wieder weg
        e.sel = None;
        let n = e.draft.len();
        assert_eq!(e.insert(Insert::Blank, 0), Ok((n, true)));
        assert_eq!(e.draft.len(), n + 1);
        e.commit(n, "   ", 0);
        assert_eq!(e.draft.len(), n);
        assert_eq!(e.sel, Some(n - 1));
        // Zeile leer gemacht: gelöscht
        e.commit(0, "", 0);
        assert_eq!(e.draft[0], "M0 (Pause)");
        // alles zurück, dann wieder vor
        let after = e.draft.clone();
        while e.undo_redo(true, 0) == Ok(true) {}
        assert_eq!(e.draft, e.base);
        assert!(e.can_apply() == e.changed());
        while e.undo_redo(false, 0) == Ok(true) {}
        assert_eq!(e.draft, after);
        // neue Änderung löscht Wiederholen
        e.undo_redo(true, 0).unwrap();
        e.sel = Some(0);
        e.delete_selected(0).unwrap();
        assert!(e.redo.is_empty());
    }

    #[test]
    fn locked_lines_stay_locked() {
        let mut e = Editor::new(v(&["a", "b", "c", "d"]), Some(1), true);
        // Grenze 2: Zeilen 0 und 1 gesperrt; Einfügen nach Zeile 1 (= an 2) geht
        assert_eq!(e.delete_selected(2), Err(Msg::Locked));
        assert_eq!(e.commit(1, "x", 2), None);
        assert_eq!(e.draft, e.base);
        assert_eq!(e.insert(Insert::Dwell, 2), Ok((2, false)));
        e.sel = Some(0);
        assert_eq!(e.insert(Insert::Dwell, 2), Err(Msg::Locked));
        // alles gesperrt (Grenze unbekannt)
        e.sel = Some(3);
        assert_eq!(e.delete_selected(LOCKED_ALL), Err(Msg::Locked));
        // Rückgängig darf keine Zeile vor der Grenze ändern; Grenze ist inzwischen weiter
        assert_eq!(e.undo_redo(true, 3), Err(Msg::Locked));
        assert_eq!(e.undo.len(), 1);
        assert_eq!(e.undo_redo(true, 2), Ok(true));
        assert_eq!(e.draft, e.base);
        // Vorschub allein bei laufendem Job: Hinweis auf den Override
        assert_eq!(e.commit(3, "f 1200", 2), Some(Msg::FeedHint));
        assert_eq!(e.commit(3, "F1200 G1", 2), None);
        e.live = false;
        assert_eq!(e.commit(3, "F900", 2), None);
    }

    #[test]
    fn small_helpers() {
        assert!(is_feed_only("F1200") && is_feed_only("f 12.5") && !is_feed_only("F") && !is_feed_only("G1 F100"));
        assert_eq!(clean_input("  G1\r\n\nX2 \n"), "G1 X2");
        assert_eq!(strip_comments("G1 (a) X1 (b ; c"), "G1  X1 (b ");
        assert_eq!(feed_word("G1 X1 f 30.5"), Some("30.5"));
        assert_eq!(feed_word("G1 X1 F"), None);
        assert_eq!(SNIPPETS.len(), 6);
    }

    /// Bausteine: jede Zeile ist ein Befehl, und wo das Werkzeug weg soll, hebt die erste Zeile zuerst an
    #[test]
    fn snippets_are_commands_and_lift_first() {
        for (id, lines) in SNIPPETS {
            assert!(!lines.is_empty() && lines.iter().all(|l| has_command(l) && clean_input(l) == *l), "{id}");
            if ["lift", "tool", "end"].contains(&id) {
                assert!(lines[0].starts_with("G0 Z") && !lines[0].contains('-'), "{id}");
            }
        }
        let ids: std::collections::BTreeSet<&str> = SNIPPETS.iter().map(|s| s.0).collect();
        assert_eq!(ids.len(), SNIPPETS.len());
    }
}
