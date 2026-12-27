//! „LÄUFT BEI MIR“: RÜCKMELDUNG, MIT WELCHER MASCHINE CNC CRAFT LÄUFT UND WAS DAMIT KLAPPT. Hier steht nur die Rechnung:
//! Text und Adresse der GitHub-Seite bauen, und wann das Programm danach fragt. Bereinigt wird mit demselben Modul wie der
//! Fehlerbericht (bugrep.rs: keine IPs, WLAN-Namen, Passwörter, Benutzernamen).
//!
//! Das Programm schickt selbst nichts ab und zählt nichts: Der Nutzer sieht den ganzen Text und sendet ihn auf GitHub.
use crate::bugrep::{self, BugInfo};

/// Formular in .github/ISSUE_TEMPLATE
pub const TEMPLATE: &str = "machine_report.yml";
/// Seite mit den Maschinen, die schon gemeldet sind (tools/website/build.py)
const LIST_URL: &str = "https://andys-3d-world.github.io/cnc-craft/machines.html";
/// Liste der getesteten Maschinen auf der Webseite (Deutsch oder Englisch)
pub fn list_url(lang: &str) -> String {
    if lang == "de" { LIST_URL.replace("/machines", "/de/machines") } else { LIST_URL.into() }
}

/// Was man ankreuzen kann, so wie es auf GitHub steht (auf dem Bildschirm: ok.part.0 …)
pub const PARTS: [&str; 10] = [
    "Connecting and jogging",
    "Homing and zero point",
    "Pause and Stop",
    "Milling",
    "Laser cutting and engraving",
    "Plasma cutting",
    "Plotter (pen or knife)",
    "Rotary axis",
    "Tool change",
    "Probing and height map",
];
/// 0 = nicht probiert (steht nicht im Bericht)
pub const STATES: [&str; 4] = ["not tried", "works", "works partly", "does not work"];
pub const N: usize = PARTS.len();

/// Texte der Felder (länger wird auf GitHub nur unlesbar)
pub const MAX_LINE: usize = 120;
pub const MAX_NOTE: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OkReport {
    /// Hersteller, Modell, Größe
    pub machine: String,
    pub board: String,
    pub firmware: String,
    /// "" | "usb" | "net"
    pub connection: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    /// je Eintrag in PARTS eine Zahl aus STATES
    pub parts: [u8; N],
    pub note: String,
}

/// Der Eintrag in PARTS zu einer Maschinen-Art (project::MODES); Drehbank hat keinen eigenen
pub fn part_of(mode: &str) -> Option<usize> {
    match mode {
        "mill" => Some(3),
        "laser" => Some(4),
        "plasma" => Some(5),
        "plotter" => Some(6),
        _ => None,
    }
}

impl OkReport {
    pub fn new(info: &BugInfo, machine: &str) -> OkReport {
        OkReport {
            machine: one_line(machine),
            board: one_line(&info.board),
            firmware: one_line(&info.firmware),
            connection: info.connection.clone(),
            version: info.version.clone(),
            os: info.os.clone(),
            arch: info.arch.clone(),
            ..Default::default()
        }
    }

    /// Nach einem fertigen Job: verbunden war die Maschine sicher, die Arbeit selbst nach der Antwort des Nutzers
    pub fn after_job(&mut self, mode: &str, all_good: bool) {
        self.parts[0] = 1;
        if let Some(i) = part_of(mode) {
            self.parts[i] = if all_good { 1 } else { 2 };
        }
    }

    /// Fehlt noch etwas? [Maschine, nichts angekreuzt]
    pub fn missing(&self) -> [bool; 2] {
        [bugrep::is_blank(&self.machine), self.parts.iter().all(|p| *p == 0)]
    }

    /// „Milling: works“ …
    fn lines(&self) -> Vec<String> {
        PARTS.iter().zip(self.parts).filter(|(_, s)| *s > 0).map(|(p, s)| format!("- {p}: {}", STATES[(s as usize).min(3)])).collect()
    }

    /// Felder des Formulars (Name dort, Überschrift im Text, Inhalt – bereinigt, leere fehlen)
    fn fields(&self) -> Vec<(&'static str, &'static str, String)> {
        let line = |s: &str| one_line(&bugrep::clean_text(s));
        let conn = if self.connection.is_empty() { String::new() } else { bugrep::conn_text(&self.connection).to_string() };
        let note: String = bugrep::clean_text(self.note.trim()).chars().take(MAX_NOTE).collect();
        [
            ("machine", "Machine", line(&self.machine)),
            ("board", "Board", line(&self.board)),
            ("firmware", "Firmware", line(&self.firmware)),
            ("connection", "Connection", conn),
            ("version", "CNC Craft version", line(&self.version)),
            ("os", "Operating system", bugrep::os_text(&self.os, &self.arch)),
            ("works", "What works", self.lines().join("\n")),
            ("note", "Notes", note),
        ]
        .into_iter()
        .filter(|f| !f.2.trim().is_empty())
        .collect()
    }

    /// Der ganze Bericht als Text (Vorschau, Zwischenablage)
    pub fn text(&self) -> String {
        let mut out = Vec::new();
        for (_, name, v) in self.fields() {
            if v.contains('\n') || v.starts_with("- ") || name == "Notes" {
                out.push(format!("**{name}:**\n{v}"));
            } else {
                out.push(format!("**{name}:** {v}"));
            }
        }
        out.join("\n")
    }

    /// Adresse der ausgefüllten Seite; false = die Notiz passte nicht ganz hinein (dann den ganzen Text in die Zwischenablage)
    pub fn url(&self, max: usize) -> (String, bool) {
        let f = self.fields();
        let machine = f.iter().find(|f| f.0 == "machine").map_or(String::new(), |f| f.2.clone());
        let make = |note: Option<&str>| {
            let mut q = vec![("template", TEMPLATE.to_string()), ("title", format!("[Machine] {machine}"))];
            q.extend(f.iter().filter(|f| f.0 != "note").map(|f| (f.0, f.2.clone())));
            if let Some(n) = note.filter(|n| !n.is_empty()) {
                q.push(("note", n.to_string()));
            }
            bugrep::form_address(&q)
        };
        let mut note: Vec<char> = f.iter().find(|f| f.0 == "note").map_or(vec![], |f| f.2.chars().collect());
        let full = note.len();
        let mut url = make(Some(&note.iter().collect::<String>()));
        while url.len() > max && !note.is_empty() {
            note.truncate(note.len() * 7 / 10);
            url = make(Some(&note.iter().collect::<String>()));
        }
        (url, note.len() == full)
    }
}

/// eine Zeile ohne Umbrüche, höchstens MAX_LINE Zeichen
fn one_line(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    t.trim().chars().take(MAX_LINE).collect()
}

// ------------------------------------------------------------------ Nachfrage nach einem Job

/// Geantwortet oder weggeklickt: nie wieder fragen
pub const OFF: &str = "off";
/// so oft wird höchstens gefragt, wenn niemand antwortet (die Leute stehen an der Maschine, nicht am Bildschirm)
pub const ASKS: u32 = 3;

/// Nach einem Job ohne Fehler: fragen? Some = ja, und das ist der neue Stand zum Merken
pub fn ask(saved: Option<&str>) -> Option<String> {
    let n = match saved.map(str::trim) {
        None | Some("") => 0,
        // unlesbar oder „off“: lieber gar nicht fragen
        Some(t) => t.parse::<u32>().ok()?,
    };
    (n < ASKS).then(|| (n + 1).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> BugInfo {
        BugInfo { version: "0.7.0".into(), os: "windows".into(), arch: "x86_64".into(), mode: "mill".into(), board: "MKS DLC32".into(), firmware: "GRBL 1.1h".into(), connection: "usb".into() }
    }

    #[test]
    fn report_says_what_works_and_nothing_about_the_rest() {
        let mut r = OkReport::new(&info(), "OpenBuilds LEAD 1515 · 1500 × 1500 mm");
        r.after_job("mill", true);
        r.parts[8] = 2;
        r.note = "  Runs well.  ".into();
        assert_eq!(
            r.text(),
            "**Machine:** OpenBuilds LEAD 1515 · 1500 × 1500 mm\n**Board:** MKS DLC32\n**Firmware:** GRBL 1.1h\n**Connection:** USB\n**CNC Craft version:** 0.7.0\n**Operating system:** Windows (x86_64)\n**What works:**\n- Connecting and jogging: works\n- Milling: works\n- Tool change: works partly\n**Notes:**\nRuns well."
        );
        assert_eq!(r.missing(), [false, false]);
    }

    #[test]
    fn answer_after_a_job_marks_the_right_part() {
        for (mode, part) in [("mill", 3), ("laser", 4), ("plasma", 5), ("plotter", 6)] {
            for (good, state) in [(true, 1), (false, 2)] {
                let mut r = OkReport::default();
                r.after_job(mode, good);
                let mut want = [0; N];
                (want[0], want[part]) = (1, state);
                assert_eq!(r.parts, want, "{mode} {good}");
            }
        }
        // a lathe has no line of its own: only the connection counts
        let mut r = OkReport::default();
        r.after_job("lathe", true);
        assert_eq!(r.parts.iter().filter(|p| **p > 0).count(), 1);
    }

    #[test]
    fn machine_and_one_part_are_needed() {
        let mut r = OkReport::new(&info(), " \n ");
        assert_eq!(r.missing(), [true, true]);
        r.machine = "Own router".into();
        assert_eq!(r.missing(), [false, true]);
        r.parts[2] = 3;
        assert_eq!(r.missing(), [false, false]);
    }

    #[test]
    fn nothing_private_goes_out_and_the_address_is_plain() {
        let mut i = info();
        i.board = "MKS at 192.168.1.40".into();
        let mut r = OkReport::new(&i, "Router\nline two <b>\"x\"</b>");
        r.parts[0] = 1;
        r.note = "File /Users/max/part.svg, $54=secret123, me@example.com".into();
        let (url, full) = r.url(8000);
        let text = r.text();
        for s in ["192.168", "secret123", "/max", "%2Fmax", "example.com"] {
            assert!(!text.contains(s) && !url.contains(s), "{s}: {text} {url}");
        }
        assert!(full);
        assert!(url.starts_with("https://github.com/Andys-3D-World/cnc-craft/issues/new?template=machine_report.yml&title=%5BMachine%5D+Router+line+two"), "{url}");
        assert!(url.bytes().all(|b| b.is_ascii_graphic() && !b"\"'<>".contains(&b)), "{url}");
        assert!(url.contains("&connection=USB&") && url.contains("&works=-+Connecting+and+jogging%3A+works"), "{url}");
    }

    #[test]
    fn long_note_is_cut_but_the_rest_stays() {
        let mut r = OkReport::new(&info(), "Router");
        r.parts = [1; N];
        r.note = "ä ".repeat(3000);
        // Windows opens addresses of about 2000 characters only
        let (url, full) = r.url(2000);
        assert!(!full && url.len() <= 2000, "{}", url.len());
        assert!(url.contains("Probing+and+height+map%3A+works") && url.contains("&note="));
        // even with the longest fields and no note the address fits
        r.note.clear();
        for f in [&mut r.machine, &mut r.board, &mut r.firmware] {
            *f = "x".repeat(500);
        }
        r.parts = [3; N];
        let (url, full) = r.url(2000);
        assert!(full && url.len() <= 2000, "{}", url.len());
    }

    #[test]
    fn asks_three_times_at_most_and_never_after_an_answer() {
        assert_eq!(ask(None).as_deref(), Some("1"));
        assert_eq!(ask(Some("1")).as_deref(), Some("2"));
        assert_eq!(ask(Some("2")).as_deref(), Some("3"));
        assert_eq!(ask(Some("3")), None);
        assert_eq!(ask(Some(OFF)), None);
        assert_eq!(ask(Some("broken")), None);
    }

    /// The form on GitHub has to know every field, or the text gets lost there without a word
    #[test]
    fn form_on_github_has_every_field() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../.github/ISSUE_TEMPLATE/machine_report.yml");
        // git on Windows ends the lines with \r\n
        let form = std::fs::read_to_string(path).unwrap().replace('\r', "");
        let mut r = OkReport::new(&info(), "Router");
        (r.parts[0], r.note) = (1, "x".into());
        for (id, _, _) in r.fields() {
            assert!(form.contains(&format!("    id: {id}\n")), "{id}");
        }
        for c in ["usb", "net"] {
            assert!(form.contains(&format!("        - {}\n", bugrep::conn_text(c))), "{c}");
        }
        for p in PARTS {
            assert!(form.contains(p), "{p}");
        }
    }
}
