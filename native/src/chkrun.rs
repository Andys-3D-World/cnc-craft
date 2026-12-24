//! PRÜF-LAUF IN DER STEUERUNG (`$C`, core/src/checkmode.rs) – Texte und Ergebnis (src-ui/chkrun.rs): eine Zeile in der
//! Konsole und ein Fenster mit allen Fehlern; ein Klick auf einen Fehler zeigt die Zeile in der Simulation. Der Start läuft
//! durch dieselben Prüfungen wie jeder Job (startgate.rs, run.rs); es fährt nichts, und Stopp beendet ihn.
use crate::texts::{plain, Texts};
use crate::theme;
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::Value;

/// Ein gefundener Fehler mit der Zeile im geladenen Job (0-basiert)
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub line: usize,
    pub code: i64,
    pub text: String,
}

/// Ergebnis für das Fenster
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub head: String,
    pub list: Vec<Found>,
    pub count: usize,
    /// Prüfmodus bestätigt verlassen
    pub left: bool,
    /// Fenster zeigen (vom Nutzer gestoppt und nichts gefunden: die Konsolenzeile genügt)
    pub dialog: bool,
    /// Kennung des geprüften Jobs: ist inzwischen ein anderer geladen, springt kein Klick mehr in dessen Zeilen
    pub job: Option<u64>,
}

fn origin_of(i: usize, origin: &[usize]) -> usize {
    origin.get(i).copied().unwrap_or(i)
}

fn err_text(code: &str, tx: &Texts) -> String {
    let k = format!("grbl.err.{code}");
    if tx.has_key(&k) { tx.t(&k) } else { tx.t("grbl.errUnknown") }
}

/// Warum der Prüf-Lauf nicht begann (check_why in jobrun.rs): Kennung von machine.rs check_job → Text
pub fn why(e: &str, origin: &[usize], lines: &[String], tx: &Texts) -> String {
    let mut it = e.splitn(3, ':');
    let (k, a, b) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
    match k {
        "refused" => {
            let i = origin_of(a.parse().unwrap_or(0), origin);
            tx.tv("chk.err.refused", &[("n", (i + 1).to_string()), ("line", lines.get(i).cloned().unwrap_or_default()), ("why", tx.t(&format!("chk.why.{b}")))])
        }
        "enter" => tx.tv("chk.err.enter", &[("code", a.to_string()), ("text", err_text(a, tx))]),
        _ => [format!("chk.err.{k}"), format!("m.why.{e}")].iter().find(|k| tx.has_key(k)).map_or_else(|| e.to_string(), |k| tx.t(k)),
    }
}

/// Ende des Prüf-Laufs (machine-job-done mit „check“): Zeilen für die Konsole und das Ergebnis fürs Fenster
pub fn finished(v: &Value, origin: &[usize], job: Option<u64>, tx: &Texts) -> (Vec<String>, Report) {
    let check = &v["check"];
    let aborted = v["aborted"].as_bool() == Some(true);
    let reason = v["reason"].as_str().unwrap_or("");
    let count = check["count"].as_u64().unwrap_or(0) as usize;
    let left = check["left"].as_bool() == Some(true);
    let total = v["total"].as_u64().unwrap_or(0).to_string();
    let list: Vec<Found> = check["list"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|e| Found { line: origin_of(e["index"].as_u64().unwrap_or(0) as usize, origin), code: e["code"].as_i64().unwrap_or(0), text: e["line"].as_str().unwrap_or("").to_string() })
                .collect()
        })
        .unwrap_or_default();
    let head = if aborted {
        let r = [format!("chk.why.{reason}"), format!("m.reason.{reason}")].iter().find(|k| tx.has_key(k)).map_or_else(|| reason.to_string(), |k| tx.t(k));
        tx.tv("chk.aborted", &[("reason", r), ("count", count.to_string())])
    } else if count == 0 {
        tx.tv("chk.ok", &[("n", total)])
    } else {
        tx.tv("chk.errors", &[("count", count.to_string()), ("n", total)])
    };
    let mut out = vec![format!("[$C] {head}")];
    for f in list.iter().take(5) {
        out.push(tx.tv("chk.item", &[("n", (f.line + 1).to_string()), ("line", f.text.clone()), ("code", f.code.to_string()), ("text", err_text(&f.code.to_string(), tx))]));
    }
    if !left {
        out.push(format!("⚠ {}", tx.t("chk.notLeft")));
    }
    let dialog = !(aborted && reason == "stopped" && count == 0);
    (out, Report { head, list, count, left, dialog, job })
}

impl App {
    /// Jedes Bild: Antwort auf das Einschalten des Prüfmodus, Ende des Laufs
    pub(crate) fn chk_poll(&mut self) {
        if let Some(r) = self.runner.check_rx.as_ref().map(|rx| rx.try_recv()) {
            use std::sync::mpsc::TryRecvError::{Disconnected, Empty};
            let r = match r {
                Ok(r) => Some(r),
                Err(Empty) => None,
                Err(Disconnected) => Some(Err("stopped".to_string())),
            };
            if let Some(r) = r {
                self.runner.check_rx = None;
                match r {
                    Ok(n) => self.log(self.tx.tv("chk.started", &[("n", n.to_string())])),
                    Err(e) => {
                        self.link.checking = false;
                        let none = vec![];
                        let lines = self.runner.job.as_ref().map_or(&none, |j| &j.lines);
                        let e = why(&e, &self.runner.check_origin, lines, &self.tx);
                        self.log(self.tx.tv("chk.failed", &[("e", e)]));
                    }
                }
            }
        }
        if let Some(v) = self.link.check_done.take() {
            let (out, r) = finished(&v, &self.runner.check_origin, self.runner.job.as_ref().map(|j| j.id), &self.tx);
            for l in out {
                self.log(l);
            }
            self.sg.report = Some(r).filter(|r| r.dialog);
        }
    }

    /// Fenster „In der Steuerung geprüft“
    pub(crate) fn chk_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.sg.report.clone() else { return };
        let tx = &self.tx;
        let same = r.job.is_some() && self.runner.job.as_ref().map(|j| j.id) == r.job;
        let (mut open, mut close, mut show) = (true, false, None);
        crate::theme::window(tx.t("chk.title"))
            .id(egui::Id::unique("nat-chkrun"))
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(RichText::new(&r.head).strong());
                ui.label(RichText::new(plain(&tx.t("chk.hint"))).size(11.0).color(theme::MUTED));
                if !r.left {
                    ui.colored_label(theme::DANGER, format!("⚠ {}", plain(&tx.t("chk.notLeft"))));
                }
                egui::ScrollArea::vertical().max_height(crate::theme::room(ctx).height() * 0.5).show(ui, |ui| {
                    for f in &r.list {
                        let what = tx.tv("chk.errText", &[("code", f.code.to_string()), ("text", err_text(&f.code.to_string(), tx))]);
                        let t = format!("{}  {}\n{what}", tx.tv("chk.lineN", &[("n", (f.line + 1).to_string())]), f.text);
                        if ui.add_enabled(same, egui::Button::new(t).min_size(egui::vec2(ui.available_width(), 0.0))).on_hover_text(tx.t("chk.showTip")).clicked() {
                            show = Some(f.line);
                        }
                    }
                });
                if r.count > r.list.len() {
                    ui.label(tx.tv("chk.more", &[("n", (r.count - r.list.len()).to_string())]));
                }
                ui.add_space(6.0);
                close = crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |_| {}).0;
            });
        if close || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.sg.report = None;
        }
        if let Some(l) = show {
            self.sim_loaded_job();
            self.sim_line_soon(l as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reasons_and_results_point_at_the_loaded_line() {
        let tx = Texts::new("en");
        let lines: Vec<String> = ["G81 X1 Z-1 R1 F100", "G10 L20 P0 X0"].map(String::from).to_vec();
        let o = [0, 0, 0, 1];
        let t = why("refused:3:offset", &o, &lines, &tx);
        assert!(t.contains('2') && t.contains("G10 L20 P0 X0") && t.contains(&tx.t("chk.why.offset")), "{t}");
        assert!(why("enter:8", &o, &lines, &tx).contains(&tx.t("grbl.err.8")));
        for k in ["timeout", "notidle", "busy", "alarm", "stopped", "empty", "not-grbl"] {
            assert_eq!(why(k, &o, &lines, &tx), tx.t(&format!("chk.err.{k}")), "{k}");
        }
        let v = json!({ "aborted": false, "total": 4, "acked": 4, "check": { "count": 1, "left": true, "list": [{ "index": 2, "code": 33, "line": "G2 X1" }] } });
        let (out, r) = finished(&v, &o, Some(1), &tx);
        assert_eq!(r.list, vec![Found { line: 0, code: 33, text: "G2 X1".into() }]);
        assert!(r.dialog && r.left && out.len() == 2);
        // von Hand gestoppt, nichts gefunden: kein Fenster; Prüfmodus nicht bestätigt verlassen: Warnung
        let v = json!({ "aborted": true, "reason": "stopped", "total": 4, "check": { "count": 0, "left": false, "list": [] } });
        let (out, r) = finished(&v, &o, Some(1), &tx);
        assert!(!r.dialog && out.len() == 2 && out[0].contains(&tx.t("m.reason.stopped")), "{out:?}");
        let v = json!({ "aborted": true, "reason": "checklost", "total": 4, "check": { "count": 0, "left": true, "list": [] } });
        assert!(finished(&v, &o, None, &tx).1.dialog);
    }
}
