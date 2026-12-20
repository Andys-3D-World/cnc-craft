//! WERKZEUGMAGAZIN IM PROBESTÜCK – Ablegen und Holen wie src-ui/tcflow.rs der App (up_to, step_text, atc_run, atc_swap,
//! tcf_atc_manual/atc_manual_run), Speicher wie src/magazineStore.ts (je Maschinen-Profil „id|name“), Start-Prüfung
//! wie magazine_allows in src-ui/startchkw.rs. Die Fahrschritte plant nur src-tauri/src/magazine.rs (gemountet).
//!
//! Gespeichert wird NUR in die eigene Datei des Probestücks (trial-settings.json über natstore.rs), Schlüssel
//! `cnc_craft_magazine` wie in der App – die settings.json der App bleibt unberührt.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – NICHT an einer echten Maschine ausprobiert, nur gegen fakegrbl.rs:
//!  - Die Reihe fährt nur mit grblHAL oder FluidNC (M64/M65), referenziert, in mm, mit festem Sensor und bekanntem
//!    Spindel-Inhalt (rack_blocked). Der Ablauf prüft die Firmware vor dem ersten Schritt noch einmal selbst.
//!  - Spannzange nur mit den eingetragenen M64/M65-Befehlen, erst nach der Auslaufzeit und nur bei stehender Spindel.
//!  - Quer nur auf der freien Höhe (oder als Einfahrt genau von der geplanten Stelle aus), Z runter nur über dem Platz;
//!    vor jedem Schritt wird die Lage geprüft. Ungeprüfte Plätze fragen vor JEDEM Schritt.
//!  - Vor einem Wechsel steht „In der Spindel“ auf unbekannt: bricht er ab (Stopp, Fehler), rät danach niemand –
//!    der Nutzer trägt es neu ein (mag.log.check). Ein Stopp beendet den Ablauf, nichts fährt danach von selbst weiter.
use crate::magazine::{self, Magazine, RackEnv, Slot, Step, Why};
use crate::settings::Settings;
use crate::tcio::{f3, Flow, E, R};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

pub const STORE: &str = "cnc_craft_magazine";

/// Schlüssel der gespeicherten Fräs-Maschine (machineKey in placesStore.ts)
pub fn machine_key(st: &Settings) -> String {
    crate::gcode::magazine_key(st)
}

/// gespeichertes Magazin der gewählten Maschine (magazine() in magazineStore.ts)
pub fn load(st: &Settings) -> Magazine {
    let key = machine_key(st);
    let raw = st.json(STORE).filter(Value::is_object).and_then(|all| all.get(&key).cloned()).unwrap_or(Value::Null);
    magazine::clean_magazine(&raw)
}

/// saveMagazine: bereinigt in den eigenen Speicher (alle Maschinen bleiben erhalten)
pub fn save(m: &Magazine) -> Result<Magazine, String> {
    let st = Settings::load();
    let clean = magazine::clean_magazine(&serde_json::to_value(m).unwrap_or(Value::Null));
    let mut all = st.json(STORE).filter(Value::is_object).unwrap_or_else(|| json!({}));
    all[machine_key(&st)] = serde_json::to_value(&clean).map_err(|e| e.to_string())?;
    let mut s = crate::natstore::Store::load();
    s.set(STORE, all.to_string());
    s.save()?;
    Ok(clean)
}

/// Magazin für Fenster und Ablauf: ein Stand, jede Änderung geht sofort in den Speicher
pub struct MagIo {
    m: Mutex<Magazine>,
    save: Box<dyn Fn(&Magazine) + Send + Sync>,
    /// Firmware beim Anlegen des Ablaufs: grblHAL oder FluidNC (sonst gibt es keine Ausgänge M64/M65)
    pub firmware_ok: bool,
}

impl MagIo {
    pub fn new(m: Magazine, firmware_ok: bool, save: Box<dyn Fn(&Magazine) + Send + Sync>) -> Self {
        MagIo { m: Mutex::new(m), save, firmware_ok }
    }
    pub fn get(&self) -> Magazine {
        self.m.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    /// ändern, bereinigen, speichern
    pub fn update(&self, f: impl FnOnce(&mut Magazine)) {
        let mut g = self.m.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g);
        *g = magazine::clean_magazine(&serde_json::to_value(&*g).unwrap_or(Value::Null));
        (self.save)(&g);
    }
    /// setInSpindle
    pub fn set_in_spindle(&self, n: f64) {
        self.update(|m| m.in_spindle = n);
    }
    /// mark: ein Vorgang ist ganz durchgelaufen
    pub fn mark(&self, n: f64, get: bool) {
        self.update(|m| {
            for s in m.slots.iter_mut().filter(|s| s.n == n) {
                if get {
                    s.ok_get = true;
                } else {
                    s.ok_put = true;
                }
            }
        });
    }
}

/// atcEnv der App
pub fn rack_env(connected_grbl: bool, firmware: &str, homed: bool, inches: bool, tc_mode: f64, sensor_set: f64) -> RackEnv {
    RackEnv { grbl: connected_grbl, firmware: firmware.to_string(), homed, inches, sensor: tc_mode == 1.0 && sensor_set == 1.0 }
}

/// Text einer Sperre (mag.why.X mit Platz)
pub fn why_text(tx: &crate::texts::Texts, w: &Why) -> String {
    tx.tv(&format!("mag.why.{}", w.why), &[("n", crate::jsmath::js_num(w.n))])
}

/// Start-Prüfung eines Fräs-Jobs bei eingeschalteter Reihe (magazine_allows in startchkw.rs, ohne die Rückfragen):
/// None = darf starten. Fehlt ein Werkzeug im Magazin oder darf die Reihe nicht fahren, startet der Job im Probestück
/// nicht (die App bietet dort „Start und von Hand wechseln“ an).
pub fn start_refusal(g: &RackGate, lines: &[String], tx: &crate::texts::Texts) -> Option<String> {
    let (m, blocked, ids) = (&g.m, &g.blocked, &g.ids);
    let nums = magazine::tool_numbers_in(lines);
    if nums.is_empty() {
        return None;
    }
    let tool_at = |n: f64| if n >= 1.0 { ids.get(n as usize - 1) } else { None };
    let missing: Vec<String> = nums
        .iter()
        .filter(|&&n| n == 0.0 || tool_at(n).and_then(|(id, _)| magazine::slot_for_tool(m, id)).is_none())
        .map(|&n| {
            if n != 0.0 {
                let name = tool_at(n).map(|(_, name)| format!(" {name}")).unwrap_or_default();
                format!("T{}{name}", crate::jsmath::js_num(n))
            } else {
                "T?".into()
            }
        })
        .collect();
    if !missing.is_empty() {
        return Some(tx.tv("mag.missing", &[("list", missing.join(", "))]));
    }
    if !blocked.why.is_empty() {
        return Some(why_text(tx, blocked));
    }
    // confirmSpindle: die App fragt hier; im Probestück bestätigt man im Fenster „Werkzeugmagazin“
    if !g.sure {
        return Some(tx.t("nat.mag.sureFirst"));
    }
    None
}

/// Was vor dem Start zum Werkzeugmagazin zu klären ist (magazine_allows in startchkw.rs)
#[derive(Clone, Debug, PartialEq)]
pub enum RackAsk {
    Fine,
    /// Werkzeug fehlt im Magazin oder das Magazin darf gerade nicht fahren: abbrechen oder starten und von Hand wechseln
    Hand(String),
    /// erst bestätigen, was in der Spindel steckt (Fenster „Werkzeugmagazin“)
    Sure(String),
    /// das erste Werkzeug des Jobs steckt nicht in der Spindel, sondern in diesem Platz
    First(f64),
}

/// `first` = Kennung des ersten Werkzeugs (None: unbekannt, oder Fortsetzen – dann wird nicht danach gefragt)
pub fn start_question(g: &RackGate, lines: &[String], first: Option<&str>, tx: &crate::texts::Texts) -> RackAsk {
    let slot = first.and_then(|id| magazine::slot_for_tool(&g.m, id)).map(|s| s.n).filter(|n| *n != g.m.in_spindle);
    if let Some(text) = start_refusal(g, lines, tx) {
        return if text == tx.t("nat.mag.sureFirst") { RackAsk::Sure(text) } else { RackAsk::Hand(text) };
    }
    let Some(n) = slot else { return RackAsk::Fine };
    if magazine::tool_numbers_in(lines).is_empty() {
        // kein Wechsel im Programm: die Prüfungen oben galten noch nicht
        if !g.blocked.why.is_empty() {
            return RackAsk::Hand(why_text(tx, &g.blocked));
        }
        if !g.sure {
            return RackAsk::Sure(tx.t("nat.mag.sureFirst"));
        }
    }
    RackAsk::First(n)
}

/// Stand beim Start-Klick: Magazin, Sperre (rack_blocked) und die Werkzeug-Liste (Kennung, Name)
#[derive(Clone, Debug)]
pub struct RackGate {
    pub m: Magazine,
    pub blocked: Why,
    pub ids: Vec<(String, String)>,
    /// der Nutzer hat bestätigt, was in der Spindel steckt (spindleKnown, gleiche Verbindung, gleicher Inhalt)
    pub sure: bool,
}

/// Schritt in Worten (step_text in tcflow.rs)
pub fn step_text(tx: &crate::texts::Texts, x: &Step) -> String {
    let r = |v: f64| crate::jsmath::js_num((v + 0.5).floor());
    match x {
        Step::Up { z } => tx.tv("mag.step.up", &[("z", f3(*z))]),
        Step::Xy { x, y, at, .. } => tx.tv(if at.is_some() { "mag.step.slide" } else { "mag.step.xy" }, &[("x", f3(*x)), ("y", f3(*y))]),
        Step::Z { z, feed, .. } => tx.tv("mag.step.z", &[("z", f3(*z)), ("f", crate::jsmath::js_num(*feed))]),
        Step::Out { cmd, what, .. } => {
            let _ = r;
            tx.tv(&format!("mag.step.{what}"), &[("cmd", cmd.clone())])
        }
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.1
}
/// Math.round
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

impl Flow {
    pub(crate) fn mag_io(&self) -> R<Arc<MagIo>> {
        self.mag.clone().ok_or_else(|| E::Fail(self.t("mag.err.noRust")))
    }

    /// Z nach oben auf diese Maschinen-Höhe – nie nach unten
    pub fn up_to(&self, z: f64) -> R<bool> {
        self.bail()?;
        self.io.fresh_status();
        if self.mpos(2) >= z - 0.01 {
            return Ok(true);
        }
        let fz = round(self.mag_io()?.get().feed_z);
        Ok(self.step(&format!("$J=G53 G21 Z{} F{}", f3(z), crate::jsmath::js_num(fz))) && self.settled())
    }

    /// Warten mit Abbruch
    fn pause(&self, seconds: f64) -> R<()> {
        let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds.max(0.0));
        while std::time::Instant::now() < end {
            self.bail()?;
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Ok(())
    }

    /// Schritte fahren; `ask` = vor jedem Schritt auf das Ja warten
    pub fn atc_run(&self, steps: &[Step], ask: bool) -> R<()> {
        let mag = self.mag_io()?;
        self.must(mag.firmware_ok, &self.t("mag.why.firmware"))?;
        for x in steps {
            let text = step_text(&self.io.tx, x);
            if ask {
                self.sh.lock().step_text = text.clone();
                if self.wait_user("atcStep", "") != "go" {
                    return Err(E::Cancel);
                }
            }
            self.bail()?;
            self.set_state("atc", "");
            self.log(format!("[{}] {text}", self.t("mag.title")));
            match x {
                Step::Up { z } => {
                    let ok = self.up_to(*z)?;
                    self.must(ok, "up")?;
                    continue;
                }
                Step::Out { cmd, wait, .. } => {
                    // nur bereinigte Schaltbefehle (M64/M65 P0–99) – nie etwas anderes
                    self.must(!cmd.is_empty() && magazine::clean_output(Some(&json!(cmd))) == *cmd, cmd)?;
                    self.must(self.step(cmd), cmd)?;
                    self.pause(*wait)?;
                    continue;
                }
                _ => {}
            }
            self.io.fresh_status();
            self.io.fresh_status();
            let (p0, p1, p2) = (self.mpos(0), self.mpos(1), self.mpos(2));
            match x {
                Step::Xy { x, y, feed, at } => {
                    // quer nur auf der freien Höhe – oder als Einfahrt genau von der vorgesehenen Stelle aus
                    match at {
                        Some(a) => self.must(near(p0, a.x) && near(p1, a.y) && near(p2, a.z), &self.t("mag.err.place"))?,
                        None => self.must(p2 >= mag.get().z_clear - 0.1, &self.t("mag.err.place"))?,
                    }
                    let line = format!("$J=G53 G21 X{} Y{} F{}", f3(*x), f3(*y), crate::jsmath::js_num(round(*feed)));
                    let ok = self.step(&line) && self.io.settled(120000.0);
                    self.must(ok, "xy")?;
                }
                Step::Z { z, feed, at } => {
                    self.must(near(p0, at.x) && near(p1, at.y), &self.t("mag.err.place"))?;
                    let line = format!("$J=G53 G21 Z{} F{}", f3(*z), crate::jsmath::js_num(round(*feed)));
                    let ok = self.step(&line) && self.settled();
                    self.must(ok, "z")?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Werkzeug in der Spindel ablegen (falls eins drin ist) und das neue holen. Spindel ist schon aus
    pub fn atc_swap(&self, want: Option<&Slot>) -> R<()> {
        let mag = self.mag_io()?;
        // zuerst: nur grblHAL/FluidNC – sonst bleibt alles, wie es ist (auch „In der Spindel“)
        self.must(mag.firmware_ok, &self.t("mag.why.firmware"))?;
        let m = mag.get();
        self.pause(m.spin_s.max(0.0))?;
        self.io.fresh_status();
        self.must(!(self.io.snap().spindle > 0.0), &self.t("mag.err.spindle"))?;
        let ins = m.in_spindle;
        let old = if ins > 0.0 { magazine::slot_of(&m, ins).cloned() } else { None };
        self.must(ins == 0.0 || old.is_some(), &self.t("mag.why.spindle"))?;
        if let Some(old) = old {
            let steps = magazine::put_steps(&m, &old); // erst planen: ohne Plan ändert sich nichts und nichts fährt
            self.bail()?;
            mag.set_in_spindle(-1.0);
            self.atc_run(&steps, magazine::needs_steps(&m, &old, "put"))?;
            mag.set_in_spindle(0.0);
            mag.mark(old.n, false);
        }
        if let Some(want) = want {
            let m = mag.get();
            let steps = magazine::get_steps(&m, want);
            self.bail()?;
            mag.set_in_spindle(-1.0);
            self.atc_run(&steps, magazine::needs_steps(&m, want, "get"))?;
            mag.set_in_spindle(want.n);
            mag.mark(want.n, true);
        }
        Ok(())
    }

    /// Ohne Job: Platz anfahren ("look"), ablegen ("put") oder holen ("get") – atc_manual_run in tcflow.rs
    pub fn atc_manual_run(&self, what: &str, slot: Option<&Slot>) -> R<()> {
        let mag = self.mag_io()?;
        let gc = self.read_start()?.gc;
        self.spindle_stop()?;
        let ok = self.go_safe()?;
        self.must(ok, "safe")?;
        if what == "look" {
            let Some(slot) = slot else { return Err(E::Fail(self.t("mag.err.noRust"))) };
            let steps = magazine::look_steps(&mag.get(), slot);
            self.bail()?;
            self.atc_run(&steps, true)?;
        } else if what == "put" {
            self.atc_swap(None)?;
            let mut g = self.sh.lock();
            g.ref_z = None;
            g.drift_ref = None;
        } else {
            let Some(slot) = slot else { return Err(E::Fail(self.t("mag.err.noRust"))) };
            let had = mag.get().in_spindle > 0.0;
            // Z-Nullpunkt gehört zum Werkzeug, das noch drin ist: erst messen, dann den Unterschied übernehmen
            if had && self.sh.lock().ref_z.is_none() {
                self.set_state("measureRef", "");
                let z0 = self.measure_at_sensor()?;
                self.must(z0.is_some(), &self.t("tc.err.ref"))?;
                self.sh.lock().ref_z = z0;
            }
            let rf = if had { self.sh.lock().ref_z } else { None };
            self.atc_swap(Some(slot))?;
            self.set_state("probing", "");
            {
                let mut g = self.sh.lock();
                g.ref_z = None;
                g.drift_ref = None;
            }
            let z = self.measure_at_sensor()?;
            self.must(z.is_some(), &self.t("tc.err.measure"))?;
            let z = z.unwrap_or(f64::NAN);
            if let Some(rf) = rf {
                let delta = z - rf;
                self.io.fresh_status();
                self.io.fresh_status();
                let ok = self.step("G21") && self.step(&format!("G10 L20 P0 Z{}", f3(self.wpos(2) - delta)));
                self.must(ok, "G10")?;
                self.sh.lock().delta = Some(delta);
                self.log(self.tv("tc.log.delta", &[("d", crate::jsmath::to_fixed(delta, 3))]));
            } else {
                self.log(self.t("mag.log.setZ"));
            }
            self.sh.lock().ref_z = Some(z);
            let ok = self.up_to(mag.get().z_clear)?;
            self.must(ok, "up")?;
        }
        if crate::tcio::has_word(&gc, "G91") {
            self.must(self.step("G91"), "G91")?;
        }
        if crate::tcio::has_word(&gc, "G20") {
            self.must(self.step("G20"), "G20")?;
        }
        self.set_state("idle", "");
        self.log(self.t("mag.log.done"));
        Ok(())
    }
}

/// Ablauf „ohne Job“ starten (tcf_atc_manual): Wächter an, eigener Faden; Fehler beenden keinen Job
pub fn spawn_manual(f: Flow, what: String, slot: Option<Slot>) -> std::thread::JoinHandle<()> {
    {
        let mut g = f.sh.lock();
        g.kind = "fetch".into();
        g.note.clear();
        g.delta = None;
        g.z_set = None;
        g.spindle.clear();
        g.cancelled = false;
        g.no_top_logged = false;
        g.running = true;
        g.state = "parking".into();
        g.msg.clear();
    }
    f.io.start_guard();
    std::thread::spawn(move || {
        if let Err(e) = f.atc_manual_run(&what, slot.as_ref()) {
            let cancelled = f.sh.lock().cancelled;
            let tripped = !f.io.w.guard().tripped.is_empty();
            let reason = match e {
                E::Fail(v) if !cancelled => Some(f.tv("tc.err.step", &[("e", v)])),
                _ if tripped && f.sh.lock().state != "aborted" => Some(f.t("tc.why.guard")),
                _ if !cancelled => Some(f.t("tc.why.user")),
                _ => None,
            };
            if let Some(r) = reason {
                f.sh.lock().abort_req = Some((r, false));
            }
        }
        f.io.stop_guard();
        let mut g = f.sh.lock();
        g.pending = false;
        g.running = false;
        drop(g);
        (f.wake)();
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::{Board, Contact};
    use crate::mach::Link;
    use crate::machine::RT_STATUS;
    use crate::probeio::{Pio, ProbeSet};
    use crate::spindlestart::Setting;
    use crate::tcio::{spawn, Shared};
    use crate::texts::Texts;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    fn en() -> Texts {
        Texts::new("en")
    }

    /// Reihe mit zwei Plätzen (von oben), Sensor bei X 10 / Y 20
    fn rack(in_spindle: f64, tested: bool) -> Magazine {
        magazine::clean_magazine(&json!({
            "kind": "rack", "entry": "top", "zClear": -5, "approach": 15, "feedXY": 2000, "feedZ": 800, "slow": 150,
            "open": "M64 P1", "close": "M65 P1", "openS": 0.3, "spinS": 3, "inSpindle": in_spindle,
            "slots": [
                { "n": 1, "toolId": "t1", "x": -300, "y": -10, "z": -60, "set": true, "okGet": tested, "okPut": tested },
                { "n": 2, "toolId": "t2", "x": -270, "y": -10, "z": -60, "set": true, "okGet": tested, "okPut": tested },
            ],
        }))
    }

    fn setup(contact: Contact) -> (Link, Board) {
        let (b, rd, wr) = Board::start([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0], contact);
        // Kontakt als fester Körper: die gemessene Höhe hängt nicht an der Rechnerlast
        b.sim.lock().unwrap().solid = true;
        let mut link = Link::default();
        link.attach(rd, wr);
        let t0 = Instant::now();
        let h = link.handle().unwrap();
        while link.watch.snap().reports == 0 {
            let _ = h.realtime(RT_STATUS);
            assert!(t0.elapsed() < Duration::from_secs(60), "no status");
            std::thread::sleep(Duration::from_millis(10));
        }
        (link, b)
    }

    fn run_to_change(link: &mut Link, lines: &[&str]) {
        link.start_job(lines.iter().map(|s| s.to_string()).collect()).unwrap();
        let t0 = Instant::now();
        loop {
            let _ = link.poll(&en());
            if link.tool_change.take().is_some() {
                return;
            }
            assert!(t0.elapsed() < Duration::from_secs(60), "no tool change");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    type Saved = Arc<Mutex<Vec<Magazine>>>;
    fn flow(link: &Link, m: Magazine, fw_ok: bool) -> (Flow, Arc<MagIo>, Saved) {
        let saved: Saved = Arc::new(Mutex::new(vec![]));
        let s2 = saved.clone();
        let mag = Arc::new(MagIo::new(m, fw_ok, Box::new(move |m| s2.lock().unwrap().push(m.clone()))));
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), en(), Box::new(|_| {}));
        let mut s = ProbeSet::load(None);
        for (k, v) in [("tcMode", 1.0), ("tcLift", 0.0), ("sensorSet", 1.0), ("sx", 10.0), ("sy", 20.0), ("tcSz", -20.0)] {
            s.set(k, v);
        }
        (Flow { io, sh: Arc::new(Shared::default()), s, spin: Setting::default(), wake: Box::new(|| {}), mag: Some(mag.clone()) }, mag, saved)
    }

    fn wait_for(sh: &Shared, st: &str, h: &JoinHandle<()>) {
        let t0 = Instant::now();
        loop {
            {
                let g = sh.lock();
                if g.pending && g.state == st {
                    return;
                }
            }
            assert!(!h.is_finished(), "flow ended before {st}: {:?}", sh.lock());
            assert!(t0.elapsed() < Duration::from_secs(120), "never reached {st}: {:?}", sh.lock());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn join(h: JoinHandle<()>) {
        let t0 = Instant::now();
        while !h.is_finished() {
            assert!(t0.elapsed() < Duration::from_secs(120), "flow does not end");
            std::thread::sleep(Duration::from_millis(10));
        }
        h.join().unwrap();
    }

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// die Schritte wie die App sie sendet (tcflow.rs atc_run mit get_steps/put_steps aus magazine.rs)
    #[test]
    fn step_texts_and_lines_like_the_app() {
        let m = rack(1.0, true);
        let tx = en();
        let st = magazine::put_steps(&m, &m.slots[0]);
        let texts: Vec<String> = st.iter().map(|x| step_text(&tx, x)).collect();
        assert_eq!(texts[0], tx.tv("mag.step.up", &[("z", "-5.000".into())]));
        assert_eq!(texts[1], tx.tv("mag.step.xy", &[("x", "-300.000".into()), ("y", "-10.000".into())]));
        assert_eq!(texts[2], tx.tv("mag.step.z", &[("z", "-45.000".into()), ("f", "800".into())]));
        assert_eq!(texts[4], tx.tv("mag.step.open", &[("cmd", "M64 P1".into())]));
    }

    /// Wechsel im Job mit geprüften Plätzen und „ohne Klick weiter“: Spindel aus, Referenz, ablegen, holen, messen,
    /// zurück, Job weiter – genau diese Zeilen
    #[test]
    fn rack_change_in_a_job_sends_what_the_app_sends() {
        let longer = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let l2 = longer.clone();
        let (mut link, b) = setup(Box::new(move |p: [f64; 3]| {
            let top = if l2.load(std::sync::atomic::Ordering::SeqCst) { -28.0 } else { -30.0 };
            (p[0] - 10.0).abs() < 1.0 && (p[1] - 20.0).abs() < 1.0 && p[2] <= top
        }));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        let mut m = rack(1.0, true);
        m.auto = true;
        let (f, mag, saved) = flow(&link, m.clone(), true);
        let sh = f.sh.clone();
        let want = m.slots[1].clone();
        let h = spawn(f, move |f| f.run("sensor", None, Some(want)));
        // Referenz gemessen, dann wird gewechselt: „Länger“ erst nach dem Ablegen (Zange beim Ablegen wieder zu)
        let t0 = Instant::now();
        while !b.lines().iter().any(|l| l == "M65 P1") {
            assert!(t0.elapsed() < Duration::from_secs(120) && !h.is_finished(), "{:?}", sh.lock());
            std::thread::sleep(Duration::from_millis(5));
        }
        longer.store(true, std::sync::atomic::Ordering::SeqCst);
        join(h);
        let lines = b.lines();
        let put = v(&[
            "$J=G53 G21 X-300.000 Y-10.000 F2000",
            "$J=G53 G21 Z-45.000 F800",
            "$J=G53 G21 Z-60.000 F150",
            "M64 P1",
            "$J=G53 G21 Z-45.000 F150",
            "$J=G53 G21 Z-5.000 F800",
            "M65 P1",
        ]);
        let get = v(&[
            "$J=G53 G21 X-270.000 Y-10.000 F2000",
            "M64 P1",
            "$J=G53 G21 Z-45.000 F800",
            "$J=G53 G21 Z-60.000 F150",
            "M65 P1",
            "$J=G53 G21 Z-45.000 F150",
            "$J=G53 G21 Z-5.000 F800",
        ]);
        let i = lines.iter().position(|l| l == &put[0]).unwrap_or_else(|| panic!("{lines:?}"));
        assert_eq!(lines[i..i + put.len()].to_vec(), put, "{lines:?}");
        assert_eq!(lines[i + put.len()..i + put.len() + get.len()].to_vec(), get, "{lines:?}");
        // danach: zum Sensor messen, auf die freie Höhe, zurück – und der Job läuft weiter
        assert_eq!(lines.iter().filter(|l| l.starts_with("G10 L20")).count(), 1, "{lines:?}");
        let m = mag.get();
        assert_eq!(m.in_spindle, 2.0);
        assert!(m.slots[0].ok_put && m.slots[1].ok_get);
        assert!(saved.lock().unwrap().iter().any(|m| m.in_spindle == -1.0), "unknown while changing");
        assert_eq!(sh.lock().state, "idle");
        let t0 = Instant::now();
        while link.last_done.is_none() {
            let _ = link.poll(&en());
            assert!(t0.elapsed() < Duration::from_secs(60), "job does not end");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(b.lines().last().map(String::as_str), Some("G1 X5 F600"));
        link.close_blocking();
    }

    /// Stopp mitten im Wechsel (Spannzange offen): nichts fährt mehr, „In der Spindel“ bleibt unbekannt, der Job
    /// geht nicht weiter
    #[test]
    fn stop_in_the_middle_of_a_change_stays_stopped() {
        let (mut link, b) = setup(Box::new(|p: [f64; 3]| (p[0] - 10.0).abs() < 1.0 && (p[1] - 20.0).abs() < 1.0 && p[2] <= -30.0));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        // ungeprüft: fragt vor jedem Schritt
        let m = rack(1.0, false);
        let (f, mag, _) = flow(&link, m.clone(), true);
        let sh = f.sh.clone();
        let want = m.slots[1].clone();
        let h = spawn(f, move |f| f.run("sensor", None, Some(want)));
        // Schritte bestätigen, bis die Zange offen ist
        let mut opened = false;
        for _ in 0..20 {
            wait_for(&sh, "atcStep", &h);
            let text = sh.lock().step_text.clone();
            if opened {
                break;
            }
            opened = text.contains("M64 P1");
            sh.answer("go");
            // erst weiter, wenn der Ablauf die Antwort genommen hat
            let t0 = Instant::now();
            while sh.lock().answer.is_some() {
                assert!(t0.elapsed() < Duration::from_secs(10), "answer not taken");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert!(opened);
        assert!(b.lines().contains(&"M64 P1".to_string()));
        let n = b.lines().len();
        // Stopp (wie der Stopp-Knopf: Zähler hoch, Ablauf abgebrochen)
        sh.abort("Stop pressed");
        link.stop().unwrap();
        join(h);
        std::thread::sleep(Duration::from_millis(300));
        let after: Vec<String> = b.lines()[n..].to_vec();
        assert!(after.iter().all(|l| l.starts_with('<')), "{after:?}");
        assert_eq!(mag.get().in_spindle, -1.0);
        assert!(!mag.get().slots[0].ok_put);
        link.close_blocking();
    }

    /// GRBL 1.1 (kein grblHAL/FluidNC): der Ablauf schaltet nichts und fährt nicht ans Magazin
    #[test]
    fn plain_grbl_is_refused() {
        let (mut link, b) = setup(Box::new(|p: [f64; 3]| (p[0] - 10.0).abs() < 1.0 && (p[1] - 20.0).abs() < 1.0 && p[2] <= -30.0));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        let m = rack(1.0, true);
        let (f, mag, _) = flow(&link, m.clone(), false);
        let sh = f.sh.clone();
        let want = m.slots[1].clone();
        let h = spawn(f, move |f| f.run("sensor", None, Some(want)));
        join(h);
        assert!(!b.lines().iter().any(|l| l.starts_with("M64") || l.contains("X-300.000")), "{:?}", b.lines());
        assert!(sh.lock().abort_req.as_ref().is_some_and(|(r, _)| r.contains(&en().t("mag.why.firmware"))), "{:?}", sh.lock());
        assert_eq!(mag.get().in_spindle, 1.0);
        let env = rack_env(true, "Grbl", true, false, 1.0, 1.0);
        assert_eq!(magazine::rack_blocked(&m, &env).why, "firmware");
        assert_eq!(magazine::rack_blocked(&m, &rack_env(true, "grblHAL", true, false, 1.0, 1.0)).why, "");
        assert_eq!(magazine::rack_blocked(&m, &rack_env(true, "FluidNC", true, false, 1.0, 1.0)).why, "");
        link.close_blocking();
    }

    #[test]
    fn start_check_like_the_app() {
        let tx = en();
        let m = rack(1.0, true);
        let ok = Why { why: String::new(), n: 0.0 };
        let ids = vec![("t1".to_string(), "Flat 6".to_string()), ("t2".to_string(), "Ball 3".to_string()), ("t3".to_string(), "V 60".to_string())];
        let lines = |s: &str| s.lines().map(String::from).collect::<Vec<_>>();
        let mut g = RackGate { m: m.clone(), blocked: ok.clone(), ids, sure: true };
        assert_eq!(start_refusal(&g, &lines("G1 X1\nG1 X2"), &tx), None);
        assert_eq!(start_refusal(&g, &lines("M6 T2\nG1 X1\nM6 T1"), &tx), None);
        // M6 allein nimmt das letzte T; ganz am Anfang ist es unbekannt (T?)
        assert_eq!(start_refusal(&g, &lines("M6\nM6 T3\nM6"), &tx), Some(tx.tv("mag.missing", &[("list", "T?, T3 V 60".into())])));
        g.blocked = Why { why: "unset".into(), n: 2.0 };
        assert_eq!(start_refusal(&g, &lines("M6 T2"), &tx), Some(tx.tv("mag.why.unset", &[("n", "2".into())])));
        g.blocked = ok;
        g.sure = false;
        assert_eq!(start_refusal(&g, &lines("M6 T2"), &tx), Some(tx.t("nat.mag.sureFirst")));
        // ohne Werkzeugwechsel ist nichts zu bestätigen
        assert_eq!(start_refusal(&g, &lines("G1 X1"), &tx), None);
        // das erste Werkzeug des Jobs (Start-Frage, mag.firstAsk)
        let g = RackGate { sure: true, blocked: Why { why: String::new(), n: 0.0 }, ..g };
        let ids: Vec<String> = g.ids.iter().map(|i| i.0.clone()).collect();
        let in_rack = ids.iter().find(|id| magazine::slot_for_tool(&g.m, id).is_some()).unwrap().clone();
        let n = magazine::slot_for_tool(&g.m, &in_rack).unwrap().n;
        let with = |spindle: f64, sure: bool| {
            let mut m = g.m.clone();
            m.in_spindle = spindle;
            RackGate { m, sure, ..g.clone() }
        };
        let g1 = lines("G1 X1");
        assert_eq!(start_question(&with(n, true), &g1, Some(&in_rack), &tx), RackAsk::Fine);
        assert_eq!(start_question(&with(0.0, true), &g1, Some(&in_rack), &tx), RackAsk::First(n));
        assert_eq!(start_question(&with(0.0, true), &g1, None, &tx), RackAsk::Fine);
        assert_eq!(start_question(&with(0.0, true), &g1, Some("not there"), &tx), RackAsk::Fine);
        assert_eq!(start_question(&with(0.0, false), &g1, Some(&in_rack), &tx), RackAsk::Sure(tx.t("nat.mag.sureFirst")));
        assert!(matches!(start_question(&with(n, true), &lines("M6"), Some(&in_rack), &tx), RackAsk::Hand(_)));
    }

    #[test]
    fn store_round_trip_keeps_other_machines() {
        let dir = std::env::temp_dir().join(format!("cnc-nat-mag-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let st = crate::natstore::Store::at(dir.join("trial.json"));
        let mut s = Settings::from_map(Default::default());
        s.overlay(&st);
        assert_eq!(load(&s).kind, "off");
        let m = rack(2.0, false);
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v["feedXY"], json!(2000.0));
        assert_eq!(v["slots"][0]["toolId"], json!("t1"));
        assert_eq!(magazine::clean_magazine(&v), m);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
