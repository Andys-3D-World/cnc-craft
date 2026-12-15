//! WLAN-LISTE VOM BOARD (📶 im Fenster „WLAN einrichten“, do_scan/scan/scan_hal in src-ui/wifih.rs): das Board sucht selbst
//! ([ESP410]), grblHAL nur über seine Weboberfläche. Es wird kein Passwort gelesen oder geschickt; die Namen kommen von
//! fremden Geräten und werden nur als Text gezeichnet (Steuerzeichen raus, höchstens 64 Zeichen).
use crate::camfetch;
use crate::probeio::{Pio, Watch};
use crate::texts::Texts;
use crate::wifipage::{ci_at, ip_at, is_word, tcp_host, BOARD_AP_IP};
use crate::wifiplan;
use eframe::egui::{self, RichText};
use std::time::Duration;

/// ein gefundenes Netz: Name, Signal 0…100, mit Passwort
#[derive(Clone, Debug, PartialEq)]
pub struct Ap {
    pub ssid: String,
    pub signal: f64,
    pub secure: bool,
}

/// Anzeige unter dem Feld „WLAN-Name“
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aps {
    pub shown: bool,
    pub list: Vec<Ap>,
    /// Text-Schlüssel (Hinweis oder warum es nichts gibt)
    pub note: &'static str,
}

/// parseApList: stärkste zuerst, bei gleichem Signal nach Namen
pub fn parse(lines: &[String]) -> Vec<Ap> {
    let mut v: Vec<Ap> = wifiplan::ap_list(&lines.join("\n")).into_iter().map(|(ssid, signal, secure)| Ap { ssid, signal, secure }).collect();
    v.sort_by(|a, b| b.signal.total_cmp(&a.signal).then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase())).then_with(|| a.ssid.cmp(&b.ssid)));
    v
}

/// Signal als Balken ▂▄▆█ (signalBars)
pub fn bars(p: f64) -> usize {
    if p >= 75.0 {
        4
    } else if p >= 50.0 {
        3
    } else if p >= 25.0 {
        2
    } else {
        1
    }
}

/// IP des Boards aus $I von grblHAL („IP:…“, sonst „AP IP:…“) – hal_ip in src-ui/wifih.rs
pub fn hal_ip(lines: &[String]) -> String {
    let mut ap = String::new();
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        let ws = |mut j: usize| {
            while j < s.len() && s[j].is_whitespace() {
                j += 1;
            }
            j
        };
        let mut hit: Option<(bool, String)> = None;
        'pos: for i in 0..s.len() {
            if i > 0 && is_word(s[i - 1]) {
                continue;
            }
            for with_ap in [true, false] {
                let mut j = i;
                if with_ap {
                    if !ci_at(&s, j, "AP") {
                        continue;
                    }
                    j = ws(j + 2);
                }
                if !ci_at(&s, j, "IP") {
                    continue;
                }
                j = ws(j + 2);
                if j >= s.len() || (s[j] != ':' && s[j] != '=') {
                    continue;
                }
                j = ws(j + 1);
                if let Some(e) = ip_at(&s, j) {
                    hit = Some((with_ap, s[j..e].iter().collect()));
                    break 'pos;
                }
            }
        }
        match hit {
            Some((_, ip)) if ip == "0.0.0.0" => {}
            Some((with_ap, ip)) if with_ap || ip == BOARD_AP_IP => {
                if ap.is_empty() {
                    ap = ip;
                }
            }
            Some((_, ip)) => return ip,
            None => {}
        }
    }
    ap
}

/// Suche im eigenen Faden; Fehler = Text-Schlüssel. Der erste Aufruf liefert oft noch nichts, daher mehrere Versuche
pub fn scan(io: &Pio, w: &Watch, fw: &str, target: &str, web: &dyn Fn(&str, &str) -> Result<String, String>, pause: f64) -> Result<Vec<Ap>, &'static str> {
    if fw == "grblhal" {
        let mut host = tcp_host(target);
        if host.is_empty() {
            w.tap(true);
            io.send_and_wait("$I", 3000.0, true);
            io.sleep(150.0);
            host = hal_ip(&w.tap(false));
        }
        if host.is_empty() {
            return Err("wifi.scanHalNoIp");
        }
        for _ in 0..3 {
            if io.stopped() {
                return Ok(vec![]);
            }
            let body = web(&host, "[ESP410]").map_err(|e| if e.contains("auth") { "wifi.scanHalAuth" } else { "wifi.scanHalWeb" })?;
            let l = parse(&[body]);
            if !l.is_empty() {
                return Ok(l);
            }
            io.sleep(pause);
        }
        return Ok(vec![]);
    }
    for _ in 0..4 {
        if io.stopped() || !io.connected() {
            return Ok(vec![]);
        }
        w.tap(true);
        let a = io.send_and_wait("[ESP410]", 12000.0, true);
        // Rest der Antwort abwarten
        io.sleep(400.0);
        let lines = w.tap(false);
        if !a.ok && lines.is_empty() {
            return Err("wifi.scanFailed");
        }
        let l = parse(&lines);
        if !l.is_empty() {
            return Ok(l);
        }
        io.sleep(pause);
    }
    Ok(vec![])
}

pub fn web(h: &str, c: &str) -> Result<String, String> {
    camfetch::web_command(h, c, Duration::from_secs(5))
}

impl Aps {
    pub fn from(r: Result<Vec<Ap>, &'static str>) -> Aps {
        match r {
            Ok(l) if l.is_empty() => Aps { shown: true, list: l, note: "wifi.scanNone" },
            Ok(list) => Aps { shown: true, list, note: "wifi.scanHint" },
            Err(note) => Aps { shown: true, list: vec![], note },
        }
    }
    /// Liste zeichnen; Rückgabe: angeklickter Name
    pub fn show(&self, ui: &mut egui::Ui, tx: &Texts, busy: bool) -> Option<String> {
        use crate::theme::{self, MUTED, TEXT, W};
        if !self.shown && !busy {
            return None;
        }
        let mut picked = None;
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                crate::emotext::label(ui, &tx.t("wifi.scanning"), theme::font(9.4, W::Regular), MUTED);
            });
            return None;
        }
        egui::ScrollArea::vertical().id_salt("wifi-aps").max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
            for a in &self.list {
                let name: String = a.ssid.chars().filter(|c| !c.is_control()).take(64).collect();
                let n = bars(a.signal);
                let r = ui
                    .horizontal(|ui| {
                        // Signal als vier Balken
                        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 14.0), egui::Sense::hover());
                        for i in 0..4 {
                            let h = 4.0 + 3.0 * i as f32;
                            let b = egui::Rect::from_min_max(egui::pos2(r.min.x + 4.5 * i as f32, r.max.y - h), egui::pos2(r.min.x + 4.5 * i as f32 + 3.0, r.max.y));
                            ui.painter().rect_filled(b, 1, if i < n { TEXT } else { theme::BORDER });
                        }
                        let w = ui.available_width() - 70.0;
                        let r = ui.add_sized([w.max(80.0), 20.0], egui::Button::new(RichText::new(&name).font(theme::font(10.4, W::Regular))).truncate().frame(false));
                        let lock = if a.secure { "🔒".to_string() } else { tx.t("wifi.open") };
                        crate::emotext::label(ui, &lock, theme::font(9.4, W::Regular), MUTED);
                        r
                    })
                    .inner;
                if r.on_hover_text(format!("{} %", crate::jsmath::js_num(a.signal))).clicked() {
                    picked = Some(a.ssid.clone());
                }
            }
        });
        if !self.note.is_empty() {
            crate::emotext::label(ui, &tx.t(self.note), theme::font(9.4, W::Regular), MUTED);
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{"AP_LIST":[{"SSID":"b","SIGNAL":"40","IS_PROTECTED":"1"},{"SSID":"Home","SIGNAL":"80","IS_PROTECTED":"1"},{"SSID":"a","SIGNAL":"40","IS_PROTECTED":"0"},{"SSID":"Home","SIGNAL":"20","IS_PROTECTED":"1"}]}"#;

    #[test]
    fn list_is_sorted_and_names_come_once() {
        let l = parse(&[LIST.into()]);
        assert_eq!(l.iter().map(|a| a.ssid.as_str()).collect::<Vec<_>>(), ["Home", "a", "b"]);
        assert_eq!((l[0].signal, l[0].secure, l[1].secure), (80.0, true, false));
        assert_eq!([75.0, 50.0, 25.0, 3.0].map(bars), [4, 3, 2, 1]);
        assert!(parse(&["ok".into()]).is_empty());
    }

    #[test]
    fn grblhal_address_prefers_the_home_network() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(hal_ip(&l(&["[AP IP:192.168.4.1]", "[IP:10.0.0.7]"])), "10.0.0.7");
        assert_eq!(hal_ip(&l(&["[AP IP:192.168.4.1]", "[IP:0.0.0.0]"])), "192.168.4.1");
        assert_eq!(hal_ip(&l(&["[VER:1.1f.2025:]", "[ZIP:1.2.3.4]"])), "");
    }

    #[test]
    fn a_board_without_the_command_says_so_and_grblhal_asks_the_web() {
        let (b, r, wr) = crate::fakegrbl::Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        let mut link = crate::mach::Link::default();
        link.attach(r, wr);
        let tx = Texts::new("en");
        let t0 = std::time::Instant::now();
        while link.welcomes == 0 && t0.elapsed().as_secs() < 3 {
            link.poll(&tx);
            std::thread::sleep(Duration::from_millis(5));
        }
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), tx, Box::new(|_| {}));
        let none = |_: &str, _: &str| -> Result<String, String> { panic!("no web") };
        let got = scan(&io, &link.watch, "esp32", "", &none, 1.0);
        assert!(got == Err("wifi.scanFailed") || got == Ok(vec![]), "{got:?}");
        assert!(b.lines().iter().any(|l| l == "[ESP410]"), "{:?}", b.lines());
        let ok = |h: &str, c: &str| -> Result<String, String> {
            assert_eq!((h, c), ("10.0.0.7", "[ESP410]"));
            Ok(LIST.into())
        };
        assert_eq!(scan(&io, &link.watch, "grblhal", "tcp://10.0.0.7:23", &ok, 1.0).unwrap().len(), 3);
        let auth = |_: &str, _: &str| -> Result<String, String> { Err("auth-not-supported".into()) };
        assert_eq!(scan(&io, &link.watch, "grblhal", "tcp://10.0.0.7:23", &auth, 1.0), Err("wifi.scanHalAuth"));
    }

    #[test]
    fn texts_exist() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for k in ["wifi.scanTip", "wifi.scanning", "wifi.scanHint", "wifi.scanNone", "wifi.scanFailed", "wifi.scanHalNoIp", "wifi.scanHalAuth", "wifi.scanHalWeb", "wifi.open"] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
    }
}
