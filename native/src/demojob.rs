//! START OHNE MASCHINE = VORFÜHRUNG (Demo in src-ui/jobrun.rs): zählt die Zeilen des geladenen Jobs durch, eine je 30 ms,
//! und hält bei M0/M1 wie ein Werkzeugwechsel. Es gibt hier absichtlich keine Verbindung: die Vorführung kann nichts senden.
//! Kommt eine Maschine dazu, endet sie sofort.
use std::time::{Duration, Instant};

/// Zeit je Zeile (sleep(30) der App)
const STEP: Duration = Duration::from_millis(30);

#[derive(Debug, Clone)]
pub struct Demo {
    lines: Vec<String>,
    /// Zeilen fertig
    pub cur: usize,
    pub paused: bool,
    next: Instant,
}

/// Was in diesem Bild geschah
#[derive(Debug, Clone, PartialEq)]
pub enum Ev {
    /// M0/M1: Pause wie beim Werkzeugwechsel, mit dem Kommentar der Zeile
    ToolChange(String),
    Done,
}

/// Kommentar in Klammern und Befehl ohne Kommentare, groß
fn split(line: &str) -> (String, String) {
    let (mut note, mut code, mut deep) = (None::<String>, String::new(), None::<String>);
    for c in line.chars() {
        match (&mut deep, c) {
            (Some(d), ')') => {
                let d = std::mem::take(d);
                note.get_or_insert(d);
                deep = None;
            }
            (Some(d), c) => d.push(c),
            (None, '(') => deep = Some(String::new()),
            (None, ';') => break,
            (None, c) => code.push(c),
        }
    }
    (note.unwrap_or_default(), code.trim().to_uppercase())
}

impl Demo {
    pub fn new(lines: Vec<String>, from: usize, now: Instant) -> Demo {
        Demo { cur: from.min(lines.len()), lines, paused: false, next: now }
    }
    pub fn total(&self) -> usize {
        self.lines.len()
    }
    /// Pause/Weiter; weiter geht es ab jetzt, nichts wird nachgeholt
    pub fn toggle(&mut self, now: Instant) {
        self.paused = !self.paused;
        self.next = now;
    }
    /// bis jetzt fällige Zeilen; nach einer langen Lücke (Fenster verdeckt) höchstens 40 auf einmal
    pub fn tick(&mut self, now: Instant) -> Vec<Ev> {
        let mut out = vec![];
        for _ in 0..40 {
            if self.paused || now < self.next {
                return out;
            }
            let Some(l) = self.lines.get(self.cur) else {
                self.paused = true;
                out.push(Ev::Done);
                return out;
            };
            let (note, code) = split(l);
            self.cur += 1;
            self.next += STEP;
            if matches!(code.as_str(), "M0" | "M00" | "M1" | "M01") {
                self.paused = true;
                out.push(Ev::ToolChange(note));
            }
        }
        self.next = now + STEP;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_lines_and_pauses_at_a_tool_change() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let l = ["G21", "G0 X1 (M0)", "m0 (Tool 2) ; now", "G1 X2"].map(String::from).to_vec();
        let mut d = Demo::new(l, 0, t0);
        assert!(d.tick(ms(0)).is_empty() && d.cur == 1);
        assert!(d.tick(ms(10)).is_empty() && d.cur == 1);
        assert!(d.tick(ms(30)).is_empty() && d.cur == 2 && !d.paused, "M0 in a comment is no pause");
        assert_eq!(d.tick(ms(60)), vec![Ev::ToolChange("Tool 2".into())]);
        assert!(d.paused && d.tick(ms(9000)).is_empty() && d.cur == 3);
        d.toggle(ms(9000));
        assert!(d.tick(ms(9000)).is_empty() && d.cur == 4);
        assert_eq!(d.tick(ms(9030)), vec![Ev::Done]);
        assert!(d.tick(ms(99000)).is_empty());
        // ab einer Zeile
        let d = Demo::new(vec!["G0".into(); 5], 3, t0);
        assert_eq!((d.cur, d.total()), (3, 5));
    }
}
