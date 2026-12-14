//! grblHAL-BESCHREIBUNGEN UND BOARD-INFO AUF DER SEITE „EINSTELLUNGEN ($$)“ – wie load_hal_details / auto_load_hal und
//! der grblHAL-Teil von page_model in src-ui/settingsh.rs, Karte `board` in src-ui/settingsw.rs.
//!
//! grblHAL: einmal je Verbindung (nach dem Lesen, nur Idle/Alarm, ohne Job) still `$EG`, `$ES`, `$ESG` fragen; die
//! Zeilen liest halinfo.rs der App (unverändert eingebunden). Danach stehen die übrigen Werte nach grblHAL-Gruppe mit
//! Name, Beschreibung, Einheit, Bereich und „wirkt nach Neustart“ da; Feldart wie vom Board gemeldet (hal_kind).
//! Namen und Beschreibungen vom Board sind fremder Text: nur als Text gezeichnet.
//! Anders als die App: die festen Gruppen oben behalten ihre eigene Feldart (die App nimmt dort die Art vom Board).
use crate::setpage::{card, field, Change, View};
use crate::texts::Texts;
use crate::theme::{self, W};
use crate::theme::{ACCENT, DIM, MUTED, TEXT, WARNING};
use eframe::egui::{self, vec2, RichText};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HalSet {
    pub group: f64,
    pub name: String,
    pub unit: String,
    pub ty: f64,
    pub labels: Vec<String>,
    pub min: String,
    pub max: String,
    pub reboot: bool,
    pub desc: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HalData {
    /// "$n" → Angaben
    pub settings: HashMap<String, HalSet>,
    pub groups: Vec<(f64, String)>,
}

impl HalData {
    /// Zeilen der Antworten lesen (halinfo.rs: parse_line je Zeile, am Ende flush)
    pub fn from_lines(lines: &[String]) -> HalData {
        let mut h = crate::halinfo::Hal::default();
        for l in lines {
            h.parse_line(l);
        }
        h.flush();
        let s = h.summary();
        let f = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let st = |v: &Value| v.as_str().unwrap_or("").to_string();
        let settings = s["settings"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|x| {
                        let id = f(&x["id"]);
                        (
                            format!("${}", crate::jsmath::js_num(id)),
                            HalSet {
                                group: f(&x["group"]),
                                name: st(&x["name"]),
                                unit: st(&x["unit"]),
                                ty: f(&x["type"]),
                                labels: x["labels"].as_array().map(|l| l.iter().map(st).collect()).unwrap_or_default(),
                                min: st(&x["min"]),
                                max: st(&x["max"]),
                                reboot: x["reboot"].as_bool().unwrap_or(false),
                                desc: st(&x["desc"]),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let groups = s["groups"].as_array().map(|a| a.iter().map(|g| (f(&g[0]), st(&g[1]))).collect()).unwrap_or_default();
        HalData { settings, groups }
    }
    pub fn loaded(&self) -> bool {
        !self.settings.is_empty()
    }
}

/// Feldart wie vom Board gemeldet (hal_kind)
pub fn hal_kind(ty: f64) -> &'static str {
    match ty {
        x if x == 0.0 => "bool",
        x if x == 1.0 || x == 2.0 => "bits",
        x if x == 3.0 => "radio",
        x if x == 4.0 => "mask",
        x if x == 6.0 => "float",
        x if x == 7.0 || x == 9.0 => "text",
        x if x == 8.0 => "password",
        _ => "int",
    }
}

/// übrige Werte nach grblHAL-Gruppe: (Gruppe, Schlüssel) – Gruppen in Zahlenfolge, ohne Gruppe (-1) zuerst
pub fn by_group(others: &[String], hal: &HalData) -> Vec<(f64, Vec<String>)> {
    let mut out: Vec<(f64, Vec<String>)> = vec![];
    for k in others {
        let g = hal.settings.get(k).map(|s| s.group).unwrap_or(-1.0);
        match out.iter_mut().find(|(x, _)| *x == g || (x.is_nan() && g.is_nan())) {
            Some((_, l)) => l.push(k.clone()),
            None => out.push((g, vec![k.clone()])),
        }
    }
    // Array.sort mit a - b: NaN bleibt, wo es ist (stabile Sortierung, NaN-Vergleich = gleich)
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// eigener Name/eigene Beschreibung (hal.{n}.n/.d, $44–$49 hal.homeCycle.*): Texte der App, sonst die des Boards
pub fn names(tx: &Texts, key: &str, s: Option<&HalSet>) -> (String, Option<String>, Option<String>) {
    let n = crate::setpage::parse_int(key.trim_start_matches('$'));
    let cycle = (44.0..=49.0).contains(&n);
    let tn = crate::jsmath::js_num(if n == 310.0 || n == 320.0 { 300.0 } else { n });
    let (nk, dk) = if cycle { ("hal.homeCycle.n".to_string(), "hal.homeCycle.d".to_string()) } else { (format!("hal.{tn}.n"), format!("hal.{tn}.d")) };
    let vars = [("n", crate::jsmath::js_num(n - 43.0))];
    let name = if tx.has_key(&nk) { tx.tv(&nk, &vars) } else { s.filter(|s| !s.name.is_empty()).map(|s| s.name.clone()).unwrap_or_else(|| key.to_string()) };
    let own_desc = tx.has_key(&dk).then(|| tx.tv(&dk, &vars)).filter(|d| !d.is_empty());
    let board_desc = if tx.has_key(&dk) { None } else { s.filter(|s| !s.desc.is_empty()).map(|s| s.desc.clone()) };
    (name, own_desc, board_desc)
}

/// die übrigen Werte mit grblHAL-Angaben zeichnen; meldet Änderungen
pub fn hal_sections(ui: &mut egui::Ui, tx: &Texts, v: &View, bufs: &mut HashMap<String, String>, hal: &HalData, others: &[String]) -> Vec<(String, Change)> {
    let mut changes = vec![];
    for (g, keys) in by_group(others, hal) {
        let own = (g >= 0.0).then(|| hal.groups.iter().find(|(id, _)| *id == g).map(|(_, n)| n.clone())).flatten().filter(|n| !n.is_empty());
        let title = format!("{} ({})", own.unwrap_or_else(|| tx.t("sp.group.other")), keys.len());
        card(ui, &title, |ui| {
            for key in &keys {
                let s = hal.settings.get(key);
                let (name, own_desc, board_desc) = names(tx, key, s);
                let kind = match s {
                    Some(s) => hal_kind(s.ty),
                    None => v.other_kind(key),
                };
                ui.horizontal(|ui| {
                    let col = if v.edited(key) { ACCENT } else { MUTED };
                    ui.add_sized(vec2(46.0, 18.0), egui::Label::new(RichText::new(key).monospace().color(col)));
                    ui.vertical(|ui| {
                        ui.set_max_width((ui.available_width() - 260.0).max(160.0));
                        ui.label(RichText::new(&name).color(TEXT));
                        for d in [&own_desc, &board_desc].into_iter().flatten() {
                            ui.label(RichText::new(d).color(DIM).font(theme::font(9.2, W::Regular)));
                        }
                        if let Some(s) = s {
                            if !s.min.is_empty() || !s.max.is_empty() {
                                let or = |x: &str| if x.is_empty() { "–".to_string() } else { x.to_string() };
                                ui.label(RichText::new(tx.tv("sp.hal.range", &[("min", or(&s.min)), ("max", or(&s.max))])).color(DIM).font(theme::font(9.2, W::Regular)));
                            }
                            if s.reboot {
                                ui.label(RichText::new(format!("↻ {}", tx.t("sp.hal.reboot"))).color(WARNING).font(theme::font(9.2, W::Regular)));
                            }
                        }
                    });
                    let labels = s.map(|s| s.labels.as_slice()).unwrap_or(&[]);
                    if let Some(c) = hal_field(ui, tx, v, bufs, key, kind, labels) {
                        changes.push((key.clone(), c));
                    }
                    if let Some(u) = s.map(|s| s.unit.as_str()).filter(|u| !u.is_empty()) {
                        ui.label(RichText::new(u).color(MUTED));
                    }
                });
                ui.add_space(2.0);
            }
        });
    }
    changes
}

/// Feld nach grblHAL-Art: Auswahl (radio) und Bit-Felder mit den Namen vom Board, sonst wie die übrigen Felder
fn hal_field(ui: &mut egui::Ui, tx: &Texts, v: &View, bufs: &mut HashMap<String, String>, key: &str, kind: &str, labels: &[String]) -> Option<Change> {
    if !v.settings.contains_key(key) && !v.edited(key) {
        return field(ui, tx, v, bufs, key, kind, None, false);
    }
    let cur = v.cur(key);
    match kind {
        "radio" if !labels.is_empty() => {
            let n = crate::setpage::parse_int(&cur);
            let label = |i: usize| format!("{i} – {}", labels[i]);
            let shown = (n >= 0.0 && (n as usize) < labels.len()).then(|| label(n as usize)).unwrap_or_else(|| cur.clone());
            let mut pick = None;
            egui::ComboBox::from_id_salt(("sp-hal-radio", key)).selected_text(shown).width(200.0).show_ui(ui, |ui| {
                for i in 0..labels.len() {
                    if ui.selectable_label(n == i as f64, label(i)).clicked() {
                        pick = Some(i.to_string());
                    }
                }
            });
            pick.map(|p| Change("enum".into(), p, false, 0))
        }
        "bits" if !labels.is_empty() => {
            let m = crate::setpage::bits_of(&cur);
            let mut out = None;
            ui.vertical(|ui| {
                for (i, l) in labels.iter().enumerate().take(31) {
                    if l.is_empty() || l == "N/A" {
                        continue;
                    }
                    let mut c = m & (1 << i) != 0;
                    if ui.checkbox(&mut c, l).changed() {
                        out = Some(Change("mask".into(), String::new(), c, i as u32));
                    }
                }
            });
            out
        }
        "bits" | "radio" => field(ui, tx, v, bufs, key, "int", None, false),
        k => field(ui, tx, v, bufs, key, k, None, false),
    }
}

/// Karte „Board-Info“ (nur verbunden und wenn $I etwas geliefert hat)
pub fn board_card(ui: &mut egui::Ui, tx: &Texts, b: &crate::boardinfo::BoardInfo, fw_ver: &str) {
    if b.version.is_empty() && b.name.is_empty() && b.raw.is_empty() {
        return;
    }
    card(ui, &tx.t("sp.board.title"), |ui| {
        egui::Grid::new("sp-board").spacing(vec2(12.0, 3.0)).show(ui, |ui| {
            for (l, v) in crate::boardinfo::card_rows(b, fw_ver, tx) {
                ui.label(RichText::new(l).color(MUTED));
                ui.label(RichText::new(v).strong().color(TEXT));
                ui.end_row();
            }
        });
        let opts = crate::boardinfo::options_text(&b.options, tx);
        if !opts.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tx.t("sp.board.options")).color(MUTED));
                ui.label(RichText::new(opts).color(TEXT));
            });
        }
        if !b.raw.is_empty() {
            egui::CollapsingHeader::new(tx.t("sp.board.raw")).id_salt("sp-board-raw").default_open(false).show(ui, |ui| {
                ui.label(RichText::new(b.raw.join("\n")).monospace().color(DIM));
            });
        }
    });
}

/// $EG, $ES, $ESG still fragen und die Antwortzeilen sammeln (load_hal_details)
pub fn run_hal(io: &crate::probeio::Pio) -> Vec<String> {
    io.w.tap(true);
    for cmd in ["$EG", "$ES", "$ESG"] {
        let a = io.send_and_wait(cmd, 10000.0, true);
        // Stopp, Reset oder getrennt: nichts mehr schicken; ältere grblHAL-Version ohne $ES: aufhören
        if a.code == -2 || (!a.ok && cmd == "$ES") {
            break;
        }
    }
    io.w.tap(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn hal_lines_like_the_app() {
        let h = HalData::from_lines(&lines(&[
            "[SETTINGGROUP:1|0|General]",
            "[SETTINGGROUP:5|0|Spindle]",
            "[SETTING:0|1|Step pulse time|microseconds|6|###0.0|2.0||]",
            "[SETTING:14|1|Invert control pins|mask|2|Reset,Feed hold,Cycle start,Safety door|||1]",
            "[SETTING:395|5|Spindle type||3|PWM,RS485 Huanyang,MODVFD|||1]",
            "\"0\",\"Step pulse time\",\"microseconds\",\"Sets time length per step.",
            "Minimum 2 microseconds.\"",
        ]));
        assert!(h.loaded());
        let s0 = &h.settings["$0"];
        assert_eq!((s0.group, s0.name.as_str(), s0.ty, s0.min.as_str()), (1.0, "Step pulse time", 6.0, "2.0"));
        assert_eq!(s0.desc, "Sets time length per step.\nMinimum 2 microseconds.");
        assert_eq!(h.settings["$14"].labels, vec!["Reset", "Feed hold", "Cycle start", "Safety door"]);
        assert!(h.settings["$395"].reboot);
        assert_eq!(hal_kind(h.settings["$395"].ty), "radio");
        assert_eq!(h.groups, vec![(1.0, "General".to_string()), (5.0, "Spindle".to_string())]);
        let g = by_group(&lines(&["$395", "$0", "$999"]), &h);
        assert_eq!(g, vec![(-1.0, lines(&["$999"])), (1.0, lines(&["$0"])), (5.0, lines(&["$395"]))]);
    }

    #[test]
    fn own_names_first() {
        let tx = Texts::new("en");
        let h = HalSet { name: "Board name".into(), desc: "Board text".into(), ..Default::default() };
        let (n, own, board) = names(&tx, "$999", Some(&h));
        assert_eq!((n.as_str(), own, board.as_deref()), ("Board name", None, Some("Board text")));
        let (n, _, _) = names(&tx, "$12345", None);
        assert_eq!(n, "$12345");
        if tx.has_key("hal.homeCycle.n") {
            let (n, _, board) = names(&tx, "$45", Some(&h));
            assert_eq!(n, tx.tv("hal.homeCycle.n", &[("n", "2".into())]));
            assert_eq!(board, None);
        }
    }

    /// grblHAL-Schein-Board: Beschreibungen kommen über $EG/$ES/$ESG, still und in dieser Reihenfolge
    #[test]
    fn loads_from_the_fake_board() {
        use crate::fakegrbl::Board;
        use crate::mach::Link;
        let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], Box::new(|_: [f64; 3]| false));
        b.sim.lock().unwrap().canned = vec![
            ("$EG".into(), "[SETTINGGROUP:1|0|General]\r\nok\r\n".into()),
            ("$ES".into(), "[SETTING:0|1|Step pulse time|microseconds|6|###0.0|2.0||]\r\nok\r\n".into()),
            ("$ESG".into(), "\"0\",\"Step pulse time\",\"microseconds\",\"Sets time length per step.\"\r\nok\r\n".into()),
        ];
        let mut link = Link::default();
        link.attach(rd, wr);
        let io = crate::probeio::Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(|_| {}));
        let got = std::thread::spawn(move || run_hal(&io));
        let t0 = std::time::Instant::now();
        while !got.is_finished() {
            let _ = link.poll(&Texts::new("en"));
            assert!(t0.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let h = HalData::from_lines(&got.join().unwrap());
        assert_eq!(h.settings["$0"].desc, "Sets time length per step.");
        assert_eq!(h.groups, vec![(1.0, "General".to_string())]);
        assert_eq!(b.lines().iter().filter(|l| !l.starts_with('<')).cloned().collect::<Vec<_>>(), lines(&["$EG", "$ES", "$ESG"]));
        link.close_blocking();
    }
}
