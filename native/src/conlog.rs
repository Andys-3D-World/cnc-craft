//! ZEILEN DER KONSOLE wie flushConsole in src/main.ts: höchstens 1000, die ältesten fliegen raus; dieselbe Meldung direkt
//! hintereinander wird nur gezählt: „… (×25)“. Mehrzeilige Meldungen werden Zeile für Zeile eingetragen.

pub const CONSOLE_MAX: usize = 1000;

/// letzte Zeile und wie oft sie schon kam
#[derive(Default, Debug)]
pub struct Repeat {
    text: String,
    n: usize,
}

impl Repeat {
    fn shown(&self) -> String {
        if self.n > 1 {
            format!("{} (×{})", self.text, self.n)
        } else {
            self.text.clone()
        }
    }

    pub fn push(&mut self, log: &mut Vec<String>, s: &str) {
        for line in s.split('\n') {
            // steht die letzte Zeile noch da (niemand hat die Liste geleert)?
            if self.n > 0 && self.text == line && log.last().is_some_and(|l| *l == self.shown()) {
                self.n += 1;
                if let Some(l) = log.last_mut() {
                    *l = self.shown();
                }
                continue;
            }
            (self.text, self.n) = (line.to_string(), 1);
            log.push(line.to_string());
        }
        if log.len() > CONSOLE_MAX {
            log.drain(..log.len() - CONSOLE_MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_repeats_and_keeps_1000() {
        let (mut r, mut l) = (Repeat::default(), vec![]);
        for _ in 0..25 {
            r.push(&mut l, "ok");
        }
        assert_eq!(l, ["ok (×25)"]);
        r.push(&mut l, "a\nb\nb");
        assert_eq!(l, ["ok (×25)", "a", "b (×2)"]);
        l.clear();
        r.push(&mut l, "b");
        assert_eq!(l, ["b"]);
        for i in 0..2000 {
            r.push(&mut l, &i.to_string());
        }
        assert_eq!((l.len(), l[0].as_str(), l[999].as_str()), (1000, "1000", "1999"));
    }
}
