//! PAKET A11b: Fenster der Stücke aus diesem Paket in einem Aufruf aus der Zeichenschleife (main.rs), damit main.rs
//! nur eine Zeile braucht: „Werkzeuge zuweisen“ (opspanel.rs), Inlay (inlay.rs). Dazu der Einstich-Zähler nach einem
//! Plasma-Job wie in der App (src-ui/plasmaw.rs „cnc-job-done“, src/pierceCount.ts addPierces): gezählt werden die
//! Zünd-Zeilen bis zur letzten von der Maschine angenommenen Zeile (rules.rs count_pierces), gespeichert in der Datei
//! des Probestücks unter demselben Schlüssel.
use crate::natstore::Store;
use crate::settings::Settings;
use crate::stockplate::{now_iso, Pierces, PIERCE_KEY};
use crate::App;
use eframe::egui;

/// addPierces: neuer Stand und ob die Erinnerung mit diesem Job erreicht wurde (n ≤ 0: nichts)
pub fn add_pierces(p: &Pierces, n: f64, now: &str) -> Option<(Pierces, bool)> {
    if !(n > 0.0) {
        return None;
    }
    let before = p.count;
    let since = if p.since.is_empty() { now.to_string() } else { p.since.clone() };
    let reached = p.limit > 0.0 && before < p.limit && before + n >= p.limit;
    Some((Pierces { count: before + n, limit: p.limit, since }, reached))
}

/// Einstiche des eben beendeten Jobs (None: kein Plasma-Job von hier)
pub(crate) fn pierces_of(r: &crate::run::Runner, acked: usize, total: usize) -> Option<f64> {
    let job = r.job.as_ref().filter(|j| r.started == Some(j.id) && j.mode == "plasma")?;
    // abgebrochen: bis zur letzten angenommenen Zeile, sonst alle (wie to = aborted ? line : lines.length)
    let to = if acked < total { acked } else { job.send.len() };
    Some(crate::rules::count_pierces(&job.send, 0.0, to as f64) as f64)
}

impl App {
    pub(crate) fn a11b_windows(&mut self, ctx: &egui::Context) {
        self.ops_assign_window(ctx);
        self.inlay_window(ctx);
        self.gen_edit_window(ctx);
    }

    /// Job an der Maschine zu Ende (machtab.rs): `acked` von `total` Zeilen angenommen. Nur Plasma-Jobs zählen
    pub(crate) fn pierces_after_job(&mut self, acked: usize, total: usize) {
        if let Some(n) = pierces_of(&self.runner, acked, total) {
            self.pierces_add(n);
        }
    }

    /// … und für den Job einer Maschine im Hintergrund (slots.rs)
    pub(crate) fn pierces_add(&mut self, n: f64) {
        let Some((p, reached)) = add_pierces(&Pierces::load(&Settings::load()), n, &now_iso()) else { return };
        let mut own = Store::load();
        own.set(PIERCE_KEY, p.to_text());
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        let js = crate::jsmath::js_num;
        self.log(self.tx.tv("pierce.job", &[("n", js(n)), ("total", js(p.count))]));
        if reached {
            self.log(self.tx.tv("pierce.reached", &[("n", js(p.limit))]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// wie addPierces in src/pierceCount.ts
    #[test]
    fn add_like_pierce_count_ts() {
        let p = Pierces { count: 95.0, limit: 100.0, since: String::new() };
        let (q, hit) = add_pierces(&p, 5.0, "2026-12-13T10:00:00.000Z").unwrap();
        assert_eq!((q.count, hit, q.since.as_str()), (100.0, true, "2026-12-13T10:00:00.000Z"));
        let (r, hit) = add_pierces(&q, 3.0, "x").unwrap();
        assert_eq!((r.count, hit, r.since.as_str()), (103.0, false, "2026-12-13T10:00:00.000Z"));
        assert!(add_pierces(&p, 0.0, "x").is_none());
        let none = Pierces { count: 5.0, limit: 0.0, since: String::new() };
        assert!(!add_pierces(&none, 1e6, "x").unwrap().1);
        // gezählt wird mit der Rechnung der App: Zünden (M3 bzw. M62/M64) bis zur letzten angenommenen Zeile
        let lines: Vec<String> = ["G0 X0", "M3", "G1 X5", "M5", "G0 X9", "M3", "G1 X12", "M5"].iter().map(|s| s.to_string()).collect();
        assert_eq!(crate::rules::count_pierces(&lines, 0.0, 8.0), 2);
        assert_eq!(crate::rules::count_pierces(&lines, 0.0, 3.0), 1);
    }
}
