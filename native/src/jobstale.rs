//! PASST DER GELADENE JOB NOCH? (fingerprint und ok_to_start in src-ui/jobflow.rs) – ohne Fenster. Ein Job aus der Zeichnung
//! merkt sich die Zeichnung UND alle Einstellungen (Werkzeuge, Vorschub, Laser-Ebenen, Material, Felder rechts). Ist etwas
//! anders, heißt das noch nicht „veraltet“: dann wird der G-Code noch einmal gerechnet, und nur ein echter Unterschied zählt.
use crate::gcode::Job;
use crate::project::Project;
use crate::run;
use crate::settings::Settings;
use crate::texts::Texts;
use std::collections::HashMap;

/// Einstellungen, die den G-Code nicht betreffen (die Checkliste speichert sich beim „Starten“ selbst ab)
const NOT_GCODE: &[&str] = &[run::CHECKLIST_KEY];

/// Ein Job, der mit „Zur Maschine“ aus der Zeichnung gebaut wurde
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// Kennung des geladenen Jobs (run::Loaded)
    pub id: u64,
    /// Fingerabdruck, mit dem er als passend gilt (gleich dem des geladenen Jobs)
    pub print: String,
    /// G-Code, wie er gebaut wurde
    pub text: std::sync::Arc<String>,
    /// der Nutzer wollte die alte Fassung trotzdem: für diesen neueren G-Code fragt niemand noch einmal
    pub accepted: Option<String>,
    /// Zweiseitig: gebaut für die Rückseite (verglichen wird immer mit dieser Seite)
    pub back: Option<bool>,
    /// Fräsen + Laser: gebaut für Schritt 2 (verglichen wird immer mit diesem Schritt)
    pub step2: bool,
    /// Kennung des ersten Werkzeugs (Magazin, firstTool der App)
    pub first_tool: Option<String>,
}

/// Fingerabdruck von allem, was den G-Code beeinflusst
pub fn print_of(p: &Project, st: &Settings) -> String {
    format!("{}\n{}", run::fingerprint(p), st.fingerprint(NOT_GCODE))
}

impl Built {
    /// Fingerabdruck, mit dem der Job verglichen wird: sein eigener, wenn neu gerechneter G-Code derselbe ist
    /// (`again` = G-Code von jetzt, None = geht nicht mehr) – sonst der von jetzt, dann gilt er als veraltet
    pub fn settle(&self, now: String, again: impl FnOnce() -> Option<String>) -> String {
        if now == self.print {
            return now;
        }
        match again() {
            Some(g) if g == *self.text || Some(&g) == self.accepted.as_ref() => self.print.clone(),
            _ => now,
        }
    }
}

/// Alles, um einen gebauten Job mit dem Stand von jetzt zu vergleichen
pub struct Now<'a> {
    pub project: &'a Project,
    pub tx: &'a Texts,
    pub grbl: Option<&'a HashMap<String, String>>,
}

impl Now<'_> {
    /// G-Code von jetzt (für die Seite, für die der Job gebaut ist)
    pub fn gcode(&self, b: &Built, st: &Settings) -> Option<String> {
        let mut turned = None;
        if b.step2 != self.project.laser_step() {
            let mut p = self.project.clone();
            p.set_laser_step(b.step2);
            turned = Some(p);
        }
        if let Some(back) = b.back.filter(|b| *b != self.project.back_shown(self.project.active)) {
            let mut p = turned.take().unwrap_or_else(|| self.project.clone());
            p.show_side(back);
            turned = Some(p);
        }
        let project = turned.as_ref().unwrap_or(self.project);
        Job { project, settings: st, tx: self.tx, grbl: self.grbl }.make().ok()?.gcode
    }

    /// Fingerabdruck für den Vergleich mit dem geladenen Job `id`; Jobs aus den Dreh-, Relief- und 3D-Fenstern gelten wie
    /// bisher nur für ihre Zeichnung, Dateien für keine
    pub fn print(&self, built: Option<&Built>, id: Option<u64>) -> String {
        let Some(b) = built.filter(|b| Some(b.id) == id) else { return run::fingerprint(self.project) };
        let st = Settings::load();
        b.settle(print_of(self.project, &st), || self.gcode(b, &st))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b() -> Built {
        Built { id: 1, print: "P0".into(), text: "G1 X1".to_string().into(), accepted: None, back: None, step2: false, first_tool: None }
    }

    #[test]
    fn only_a_real_difference_makes_the_job_old() {
        // nichts geändert: gar nicht erst rechnen
        assert_eq!(b().settle("P0".into(), || panic!("not needed")), "P0");
        // eine Einstellung ohne Wirkung auf den G-Code
        assert_eq!(b().settle("P1".into(), || Some("G1 X1".into())), "P0");
        // Vorschub geändert: anderer G-Code
        assert_eq!(b().settle("P1".into(), || Some("G1 X1 F5".into())), "P1");
        // lässt sich nicht mehr rechnen: veraltet
        assert_eq!(b().settle("P1".into(), || None), "P1");
        // alte Fassung gewollt: für genau diese Änderung nicht noch einmal fragen, für die nächste schon
        let a = Built { accepted: Some("G1 X1 F5".into()), ..b() };
        assert_eq!(a.settle("P1".into(), || Some("G1 X1 F5".into())), "P0");
        assert_eq!(a.settle("P2".into(), || Some("G1 X1 F9".into())), "P2");
    }

    #[test]
    fn settings_are_part_of_the_print() {
        let p = Project::empty();
        let st = |kv: &[(&str, &str)]| Settings::from_map(kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        let a = print_of(&p, &st(&[("cnc_craft_tool_library", "[1]"), ("cnc_craft_x", "1")]));
        assert_eq!(a, print_of(&p, &st(&[("cnc_craft_x", "1"), ("cnc_craft_tool_library", "[1]")])));
        assert_ne!(a, print_of(&p, &st(&[("cnc_craft_tool_library", "[2]"), ("cnc_craft_x", "1")])));
        // „Nicht mehr zeigen“ in der Checkliste macht den Job nicht alt
        assert_eq!(a, print_of(&p, &st(&[("cnc_craft_tool_library", "[1]"), ("cnc_craft_x", "1"), (run::CHECKLIST_KEY, "0")])));
        let mut q = Project::empty();
        q.bed = [123.0, 45.0];
        assert_ne!(a, print_of(&q, &st(&[("cnc_craft_tool_library", "[1]"), ("cnc_craft_x", "1")])));
    }
}
