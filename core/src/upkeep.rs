//! WARTUNG UND LAUFZEITEN – nur die Rechnung, ohne Fenster und ohne Datei (Fenster und Datei: native/src/upkeepwin.rs).
//! - `Meter` schaut einer Maschine zu und zählt die Sekunden, in denen ein Auftrag wirklich fährt. Pause, Halt, Alarm und
//!   Prüf-Läufe zählen nicht, Fahren von Hand auch nicht. Er liest nur mit und schickt nie etwas.
//! - `Book` ist das Merkbuch: Stunden je Maschine und je Fräser, die letzten Aufträge und die Wartungs-Aufgaben.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// so viele Aufträge bleiben in der Liste
pub const MOST_JOBS: usize = 300;
/// so viele Aufgaben je Maschine
pub const MOST_TASKS: usize = 40;
/// länger liegen zwei Blicke auf die Maschine nie auseinander; was darüber ist (Rechner schlief), zählt nicht
const MOST_GAP: f64 = 600.0;
/// ab hier „bald fällig“
const SOON: f64 = 0.85;

// ------------------------------------------------------------------ Merkbuch

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Book {
    pub machines: BTreeMap<String, Machine>,
    pub tools: BTreeMap<String, Cutter>,
    /// die neuesten zuletzt
    pub jobs: Vec<Job>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Machine {
    pub name: String,
    pub mode: String,
    /// Sekunden, in denen ein Auftrag fuhr
    pub run: f64,
    /// davon mit eingeschalteter Spindel bzw. Laser (nur, wenn die Steuerung es meldet)
    pub on: f64,
    pub jobs: u64,
    /// Stunden, die die Maschine vor CNC Craft schon hatte (von Hand eingetragen)
    pub before: f64,
    /// erster Tag (Tage seit 1970)
    pub since: i64,
    pub tasks: Vec<Task>,
}

impl Machine {
    /// Stunden zusammen
    pub fn hours(&self) -> f64 {
        self.before + self.run / 3600.0
    }
}

/// Eine Wartungs-Aufgabe: alle so viele Stunden und/oder alle so viele Tage. 0 = zählt nicht
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Task {
    /// Kennung eines Vorschlags; leer = eigene Aufgabe mit `name`
    pub id: String,
    pub name: String,
    pub hours: f64,
    pub days: f64,
    /// zuletzt erledigt: gezählte Sekunden (`Machine::run`) und Tag
    pub at: f64,
    pub day: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Cutter {
    pub name: String,
    pub d: f64,
    pub run: f64,
    pub jobs: u64,
    /// Erinnerung nach so vielen Stunden, 0 = aus
    pub limit: f64,
    pub since: i64,
    /// so lange lief der vorige (Sekunden), 0 = noch nie gewechselt
    pub last: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Job {
    /// Anfang (Sekunden seit 1970)
    pub start: u64,
    pub name: String,
    pub machine: String,
    /// gefahrene Sekunden, ohne Pausen
    pub run: f64,
    pub end: End,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum End {
    Done,
    #[default]
    Stopped,
    /// Verbindung verloren
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Due {
    /// ohne Stunden und ohne Tage: nur ein Merkzettel
    Never,
    Fine,
    Soon,
    Now,
}

/// Wie weit eine Aufgabe ist: Anteil (1 = fällig), Rest in Stunden und in Tagen (None = zählt nicht)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    pub due: Due,
    pub share: f64,
    pub hours: Option<f64>,
    pub days: Option<i64>,
}

fn due_of(share: f64) -> Due {
    if share >= 1.0 {
        Due::Now
    } else if share >= SOON {
        Due::Soon
    } else {
        Due::Fine
    }
}

impl Task {
    pub fn left(&self, run: f64, today: i64) -> Left {
        let used = ((run - self.at) / 3600.0).max(0.0);
        // die Uhr des Rechners kann zurückgestellt worden sein
        let gone = (today - self.day).max(0) as f64;
        let hours = (self.hours > 0.0).then_some(self.hours - used);
        let days = (self.days >= 1.0).then_some((self.days - gone).ceil() as i64);
        let share = hours.map_or(0.0, |_| used / self.hours).max(days.map_or(0.0, |_| gone / self.days));
        Left { due: if hours.is_none() && days.is_none() { Due::Never } else { due_of(share) }, share, hours, days }
    }
    pub fn done(&mut self, run: f64, today: i64) {
        (self.at, self.day) = (run, today);
    }
}

impl Cutter {
    pub fn share(&self) -> Option<f64> {
        (self.limit > 0.0).then(|| self.run / 3600.0 / self.limit)
    }
    pub fn due(&self) -> Due {
        self.share().map_or(Due::Never, due_of)
    }
    /// ein neuer Fräser ist eingesetzt
    pub fn renew(&mut self, today: i64) {
        (self.last, self.run, self.jobs, self.since) = (self.run, 0.0, 0, today);
    }
}

/// Vorschläge je Maschinen-Art: Kennung, Stunden, Tage. Eigene Startwerte zum Anpassen, nicht vom Hersteller
pub fn proposals(mode: &str) -> &'static [(&'static str, f64, f64)] {
    match mode {
        "mill" => &[("clean", 10.0, 0.0), ("collet", 20.0, 0.0), ("grease", 40.0, 90.0), ("screws", 50.0, 180.0), ("cables", 100.0, 365.0), ("square", 100.0, 365.0), ("stop", 0.0, 90.0)],
        "laser" => &[("lens", 8.0, 0.0), ("exhaust", 40.0, 0.0), ("clean", 20.0, 0.0), ("mirrors", 40.0, 0.0), ("water", 0.0, 180.0), ("screws", 50.0, 180.0), ("cables", 100.0, 365.0), ("stop", 0.0, 90.0)],
        "plasma" => &[("water2", 5.0, 0.0), ("clean", 10.0, 0.0), ("slats", 20.0, 0.0), ("ground", 20.0, 0.0), ("grease", 40.0, 90.0), ("screws", 50.0, 180.0), ("cables", 100.0, 365.0), ("stop", 0.0, 90.0)],
        "lathe" => &[("clean", 10.0, 0.0), ("chuck", 20.0, 0.0), ("grease", 20.0, 90.0), ("screws", 50.0, 180.0), ("stop", 0.0, 90.0)],
        _ => &[("clean", 20.0, 0.0), ("screws", 50.0, 180.0)],
    }
}

fn sane(v: f64, max: f64) -> f64 {
    if v.is_finite() { v.clamp(0.0, max) } else { 0.0 }
}

impl Book {
    /// Aus der Datei; None = keine von uns oder beschädigt. Unmögliche Zahlen werden zu 0
    pub fn read(text: &str) -> Option<Book> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        if v["format"] != FORMAT {
            return None;
        }
        let mut b: Book = serde_json::from_value(v["data"].clone()).ok()?;
        for m in b.machines.values_mut() {
            (m.run, m.on, m.before) = (sane(m.run, 1e10), sane(m.on, 1e10), sane(m.before, 1e6));
            m.tasks.truncate(MOST_TASKS);
            for t in &mut m.tasks {
                (t.hours, t.days, t.at) = (sane(t.hours, 1e5), sane(t.days, 1e4), sane(t.at, 1e10));
            }
        }
        for t in b.tools.values_mut() {
            (t.d, t.run, t.limit, t.last) = (sane(t.d, 1e4), sane(t.run, 1e10), sane(t.limit, 1e5), sane(t.last, 1e10));
        }
        for j in &mut b.jobs {
            j.run = sane(j.run, 1e8);
        }
        b.trim();
        Some(b)
    }
    pub fn text(&self) -> String {
        format!("{}\n", serde_json::json!({ "format": FORMAT, "version": 1, "data": self }))
    }
    fn trim(&mut self) {
        let n = self.jobs.len().saturating_sub(MOST_JOBS);
        self.jobs.drain(..n);
    }

    /// Eintrag dieser Maschine. Wurde bisher ohne gewählte Maschine gezählt, gehören diese Stunden der ersten, die man wählt
    pub fn machine(&mut self, w: &Who, today: i64) -> &mut Machine {
        let none = nameless(&w.mode);
        if w.key != none && !self.machines.contains_key(&w.key) && !self.machines.iter().any(|(k, m)| *k != none && m.mode == w.mode) {
            if let Some(m) = self.machines.remove(&none) {
                self.machines.insert(w.key.clone(), m);
                for j in self.jobs.iter_mut().filter(|j| j.machine == none) {
                    j.machine = w.key.clone();
                }
            }
        }
        let m = self.machines.entry(w.key.clone()).or_insert_with(|| Machine { since: today, ..Machine::default() });
        (m.name, m.mode) = (w.name.clone(), w.mode.clone());
        m
    }

    /// Gezählte Zeit eintragen
    pub fn add(&mut self, p: &Part, today: i64) {
        let m = self.machine(&p.who, today);
        m.run += p.run;
        m.on += p.on;
        if p.first {
            m.jobs += 1;
        }
        for u in &p.tools {
            let t = self.tools.entry(u.key.clone()).or_insert_with(|| Cutter { since: today, ..Cutter::default() });
            (t.name, t.d) = (u.name.clone(), u.d);
            t.run += u.run;
            if u.first {
                t.jobs += 1;
            }
        }
        if let Some(j) = &p.job {
            self.jobs.push(j.clone());
            self.trim();
        }
    }

    /// Was der Benutzer im Fenster geändert hat (`from`), ohne die inzwischen gezählte Zeit zu verlieren
    pub fn take_edits(&mut self, from: &Book) {
        for (k, m) in &from.machines {
            if let Some(own) = self.machines.get_mut(k) {
                own.before = m.before;
                own.tasks = m.tasks.clone();
            }
        }
        for (k, t) in &from.tools {
            if let Some(own) = self.tools.get_mut(k) {
                own.limit = t.limit;
            }
        }
    }

    /// fehlende Vorschläge dazu; gezählt wird ab jetzt. Rückgabe: so viele neue
    pub fn propose(&mut self, key: &str, today: i64) -> usize {
        let Some(m) = self.machines.get_mut(key) else { return 0 };
        let n = m.tasks.len();
        for (id, hours, days) in proposals(&m.mode) {
            if m.tasks.len() < MOST_TASKS && !m.tasks.iter().any(|t| t.id == *id) {
                m.tasks.push(Task { id: id.to_string(), hours: *hours, days: *days, at: m.run, day: today, ..Task::default() });
            }
        }
        m.tasks.len() - n
    }

    /// fällige Aufgaben dieser Maschine
    pub fn due_tasks(&self, key: &str, today: i64) -> Vec<&Task> {
        self.machines.get(key).map_or(vec![], |m| m.tasks.iter().filter(|t| t.left(m.run, today).due == Due::Now).collect())
    }
}

const FORMAT: &str = "cnc-craft-upkeep";

/// Kennung, solange keine Maschine gewählt ist
pub fn nameless(mode: &str) -> String {
    format!("{mode}|")
}

// ------------------------------------------------------------------ Zähler

/// Welche Maschine (beim Anfang des Auftrags festgehalten)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    pub key: String,
    pub name: String,
    pub mode: String,
}

/// Werkzeug ab einer Zeile des Programms
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    pub from: usize,
    pub key: String,
    pub name: String,
    pub d: f64,
}

/// Was beim Anfang eines Auftrags feststeht
#[derive(Clone, Debug, Default)]
pub struct Start {
    pub who: Who,
    pub job: String,
    /// Sekunden seit 1970
    pub at: u64,
    /// aufsteigend nach `from`
    pub tools: Vec<Tool>,
}

/// Ein Blick auf die Maschine
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    pub connected: bool,
    /// ein Auftrag ist unterwegs (auch pausiert), kein Prüf-Lauf
    pub job: bool,
    /// … und er fährt gerade: keine Pause, kein Halt, kein Alarm
    pub moving: bool,
    /// Spindel oder Laser gemeldet an
    pub on: bool,
    /// Zeile im Programm
    pub line: usize,
    /// so oft wurde von hier gestartet bzw. ein Auftrag fertig
    pub starts: u64,
    pub finished: u64,
}

/// Zeit, die einzutragen ist
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub who: Who,
    pub run: f64,
    pub on: f64,
    pub tools: Vec<Used>,
    /// erstes Stück dieses Auftrags (dann zählt er)
    pub first: bool,
    /// der Auftrag ist zu Ende
    pub job: Option<Job>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Used {
    pub key: String,
    pub name: String,
    pub d: f64,
    pub run: f64,
    pub first: bool,
}

struct Open {
    start: Start,
    /// ganzer Auftrag
    total: f64,
    /// noch nicht eingetragen
    run: f64,
    on: f64,
    tools: Vec<f64>,
    seen_tool: Vec<bool>,
    booked: bool,
}

impl Open {
    fn new(start: Start) -> Self {
        let n = start.tools.len();
        Open { start, total: 0.0, run: 0.0, on: 0.0, tools: vec![0.0; n], seen_tool: vec![false; n], booked: false }
    }

    fn take(&mut self, end: Option<End>) -> Part {
        let mut tools: Vec<Used> = vec![];
        for (i, t) in self.start.tools.iter().enumerate() {
            let run = std::mem::take(&mut self.tools[i]);
            if run <= 0.0 {
                continue;
            }
            // derselbe Fräser in mehreren Abschnitten zählt als ein Auftrag
            let known = self.start.tools.iter().zip(&self.seen_tool).any(|(o, s)| *s && o.key == t.key);
            self.seen_tool[i] = true;
            match tools.iter_mut().find(|u| u.key == t.key) {
                Some(u) => u.run += run,
                None => tools.push(Used { key: t.key.clone(), name: t.name.clone(), d: t.d, run, first: !known }),
            }
        }
        let first = !std::mem::replace(&mut self.booked, true);
        let job = end.map(|end| Job { start: self.start.at, name: self.start.job.clone(), machine: self.start.who.key.clone(), run: self.total, end });
        Part { who: self.start.who.clone(), run: std::mem::take(&mut self.run), on: std::mem::take(&mut self.on), tools, first, job }
    }
}

/// Zähler einer Maschine
#[derive(Default)]
pub struct Meter {
    /// letzter Blick mit der Uhrzeit: was er zeigte, gilt bis zum nächsten
    last: Option<(f64, Seen)>,
    starts: u64,
    finished: u64,
    open: Option<Open>,
}

impl Meter {
    pub fn busy(&self) -> bool {
        self.open.is_some()
    }

    /// Ein Blick zur Zeit `now` (Sekunden, laufende Uhr). `begin` wird nur beim Anfang eines Auftrags gefragt.
    /// Rückgabe: beendete Aufträge zum Eintragen (zwei, wenn zwischen zwei Blicken einer endete und der nächste anfing)
    pub fn look(&mut self, now: f64, s: &Seen, begin: impl FnOnce() -> Start) -> Vec<Part> {
        let mut out = vec![];
        // was vor dem ersten Blick geschah, gehört nicht hierher – nur ein Auftrag, der noch läuft
        let known = self.last.is_some() || s.job;
        let (before, was) = self.last.replace((now, *s)).unwrap_or((now, Seen::default()));
        let gap = (now - before).clamp(0.0, MOST_GAP);
        let started = s.starts > std::mem::replace(&mut self.starts, s.starts) && known;
        let done = s.finished > std::mem::replace(&mut self.finished, s.finished);
        let end = |done: bool| if done { End::Done } else if s.connected { End::Stopped } else { End::Lost };
        if let Some(o) = self.open.as_mut() {
            if was.job && was.moving {
                o.total += gap;
                o.run += gap;
                if was.on {
                    o.on += gap;
                }
                let at = o.start.tools.iter().rposition(|t| t.from <= was.line);
                if let Some(i) = at {
                    o.tools[i] += gap;
                }
            }
            if started || !s.job {
                out.push(o.take(Some(end(done))));
                self.open = None;
            }
        }
        let fresh = self.open.is_none() && out.is_empty();
        if started || (s.job && fresh) {
            let mut o = Open::new(begin());
            if s.job {
                self.open = Some(o);
            } else {
                // schon vorbei, bevor hingeschaut wurde. War davor noch einer offen, gehört das „fertig“ dem neuen
                out.push(o.take(Some(end(done))));
            }
        }
        out
    }

    /// Zwischenstand zum Eintragen (damit bei einem Absturz höchstens ein paar Minuten fehlen)
    pub fn part(&mut self) -> Option<Part> {
        self.open.as_mut().filter(|o| o.run > 0.0).map(|o| o.take(None))
    }

    /// Das Programm wird beendet oder die Maschine ist weg: den offenen Auftrag abschließen
    pub fn close(&mut self, end: End) -> Option<Part> {
        self.last = None;
        self.open.take().map(|mut o| o.take(Some(end)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who() -> Who {
        Who { key: "mill|a".into(), name: "A".into(), mode: "mill".into() }
    }
    fn tool(from: usize, key: &str) -> Tool {
        Tool { from, key: key.into(), name: key.to_uppercase(), d: 6.0 }
    }
    fn start(tools: &[Tool]) -> Start {
        Start { who: who(), job: "part".into(), at: 1000, tools: tools.to_vec() }
    }
    fn run(line: usize) -> Seen {
        Seen { connected: true, job: true, moving: true, on: true, line, starts: 1, finished: 0 }
    }
    const IDLE: Seen = Seen { connected: true, job: false, moving: false, on: false, line: 0, starts: 0, finished: 0 };

    #[test]
    fn only_moving_time_counts_and_goes_to_the_right_cutter() {
        let mut m = Meter::default();
        let t = [tool(0, "a"), tool(50, "b"), tool(90, "a")];
        let mut book = Book::default();
        let see = |m: &mut Meter, at: f64, s: Seen| m.look(at, &s, || start(&t));
        assert!(see(&mut m, 0.0, IDLE).is_empty() && !m.busy());
        assert!(see(&mut m, 100.0, run(0)).is_empty() && m.busy());
        see(&mut m, 110.0, run(10)); // a
        see(&mut m, 130.0, Seen { moving: false, ..run(50) }); // a, bis hier zum Wechsel
        see(&mut m, 700.0, Seen { moving: false, ..run(50) }); // Pause
        see(&mut m, 710.0, run(60)); // noch Pause bis hier
        see(&mut m, 715.0, Seen { on: false, ..run(60) }); // 5 s b, ab hier ohne Spindel
        let half = m.part().unwrap();
        assert_eq!((half.run, half.on, half.first, half.job.is_none()), (35.0, 35.0, true, true));
        book.add(&half, 5);
        assert!(m.part().is_none());
        see(&mut m, 735.0, run(95)); // 20 s b, ab hier wieder a
        let end = see(&mut m, 736.0, Seen { starts: 1, finished: 1, ..IDLE });
        assert_eq!(end.len(), 1);
        assert!(!m.busy() && !end[0].first);
        assert_eq!(end[0].job.as_ref().map(|j| (j.run, j.end, j.start)), Some((56.0, End::Done, 1000)));
        book.add(&end[0], 6);
        let a = &book.machines["mill|a"];
        assert_eq!((a.run, a.on, a.jobs, a.since), (56.0, 36.0, 1, 5));
        assert_eq!((book.tools["a"].run, book.tools["a"].jobs), (31.0, 1));
        assert_eq!((book.tools["b"].run, book.tools["b"].jobs), (25.0, 1));
        assert_eq!(book.jobs.len(), 1);
    }

    #[test]
    fn how_a_job_ended() {
        for (s, want) in [(Seen { starts: 1, ..IDLE }, End::Stopped), (Seen { starts: 1, connected: false, ..IDLE }, End::Lost), (Seen { starts: 1, finished: 1, ..IDLE }, End::Done)] {
            let mut m = Meter::default();
            m.look(0.0, &IDLE, || panic!());
            m.look(1.0, &run(0), || start(&[]));
            let p = m.look(3.0, &s, || panic!());
            assert_eq!(p[0].job.as_ref().unwrap().end, want);
        }
        // einer, der schon vorbei ist, bevor jemand hinschaut
        let mut m = Meter::default();
        m.look(0.0, &IDLE, || panic!());
        let p = m.look(1.0, &Seen { starts: 1, finished: 1, ..IDLE }, || start(&[]));
        assert_eq!((p.len(), p[0].first, p[0].job.as_ref().unwrap().end, m.busy()), (1, true, End::Done, false));
        // der nächste fängt an, bevor das Ende des ersten gesehen wurde
        m.look(2.0, &Seen { starts: 2, finished: 1, ..run(0) }, || start(&[]));
        let p = m.look(4.0, &Seen { starts: 3, finished: 2, ..run(0) }, || start(&[]));
        assert_eq!((p.len(), p[0].job.as_ref().unwrap().end, m.busy()), (1, End::Done, true));
        // Programm zu
        assert_eq!(m.close(End::Stopped).unwrap().job.unwrap().end, End::Stopped);
        assert!(m.close(End::Stopped).is_none());
    }

    #[test]
    fn a_job_found_on_the_card_counts_once_and_sleep_does_not() {
        let mut m = Meter::default();
        m.look(0.0, &Seen { starts: 0, ..run(0) }, || start(&[]));
        m.look(5000.0, &Seen { starts: 0, ..run(0) }, || panic!());
        let p = m.look(5001.0, &IDLE, || panic!());
        assert_eq!((p.len(), p[0].run), (1, 601.0));
        assert!(m.look(5002.0, &IDLE, || panic!()).is_empty());
        // erster Blick auf eine Maschine, die früher schon gestartet wurde
        assert!(Meter::default().look(0.0, &Seen { starts: 4, finished: 3, ..IDLE }, || panic!()).is_empty());
    }

    #[test]
    fn hours_without_a_machine_go_to_the_first_one_chosen() {
        let mut b = Book::default();
        let none = Who { key: nameless("mill"), name: "Mill".into(), mode: "mill".into() };
        b.add(&Part { who: none.clone(), run: 7200.0, first: true, job: Some(Job { machine: none.key.clone(), ..Job::default() }), ..Part::default() }, 1);
        assert_eq!(b.machine(&who(), 9).hours(), 2.0);
        assert_eq!((b.machines.len(), b.jobs[0].machine.as_str(), b.machines["mill|a"].since), (1, "mill|a", 1));
        // eine zweite Maschine fängt bei null an, auch wenn wieder ohne Namen gezählt wurde
        b.add(&Part { who: none, run: 60.0, ..Part::default() }, 2);
        let second = Who { key: "mill|b".into(), ..who() };
        assert_eq!((b.machine(&second, 3).run, b.machines.len()), (0.0, 3));
    }

    #[test]
    fn tasks_become_due_by_hours_or_by_days() {
        let mut t = Task { hours: 10.0, days: 30.0, at: 3600.0, day: 100, ..Task::default() };
        let l = t.left(3600.0 * 6.0, 103);
        assert_eq!((l.due, l.share, l.hours, l.days), (Due::Fine, 0.5, Some(5.0), Some(27)));
        assert_eq!(t.left(3600.0 * 10.0, 100).due, Due::Soon);
        assert_eq!(t.left(3600.0 * 11.0, 100).due, Due::Now);
        assert_eq!(t.left(3600.0, 130).due, Due::Now);
        t.done(3600.0 * 11.0, 130);
        assert_eq!(t.left(3600.0 * 11.0, 130).share, 0.0);
        // Uhr zurückgestellt, Stunden zurückgesetzt: nicht fällig, keine Zahl unter null
        assert_eq!(t.left(0.0, 1).share, 0.0);
        assert_eq!(Task::default().left(1e9, 9999).due, Due::Never);
        let mut c = Cutter { run: 3600.0 * 5.0, limit: 5.0, jobs: 4, ..Cutter::default() };
        assert_eq!(c.due(), Due::Now);
        c.renew(7);
        assert_eq!((c.due(), c.run, c.last, c.jobs, c.since), (Due::Fine, 0.0, 18000.0, 0, 7));
        assert_eq!(Cutter { run: 1e9, ..Cutter::default() }.due(), Due::Never);
    }

    #[test]
    fn proposals_are_added_once_and_start_now() {
        for mode in ["mill", "laser", "plasma", "lathe", "plotter"] {
            let mut b = Book::default();
            let w = Who { key: "k".into(), mode: mode.into(), ..Who::default() };
            b.machine(&w, 1).run = 360000.0;
            let n = b.propose("k", 50);
            assert_eq!((n, b.propose("k", 60)), (proposals(mode).len(), 0));
            assert!(b.due_tasks("k", 50).is_empty() && b.machines["k"].tasks.iter().all(|t| t.hours > 0.0 || t.days > 0.0), "{mode}");
            assert_eq!(b.due_tasks("k", 5000).is_empty(), !proposals(mode).iter().any(|p| p.2 > 0.0));
        }
    }

    #[test]
    fn the_file_comes_back_and_broken_ones_are_refused() {
        let mut b = Book::default();
        b.add(&Part { who: who(), run: 12.5, on: 3.0, first: true, tools: vec![Used { key: "t".into(), name: "T".into(), d: 3.0, run: 12.5, first: true }], job: Some(Job { name: "ä\"<b>".into(), run: 12.5, end: End::Lost, ..Job::default() }) }, 4);
        b.propose("mill|a", 4);
        assert_eq!(Book::read(&b.text()), Some(b.clone()));
        for bad in ["", "{", "[]", "null", r#"{"format":"other","data":{}}"#, r#"{"format":"cnc-craft-upkeep","data":{"jobs":7}}"#] {
            assert_eq!(Book::read(bad), None, "{bad}");
        }
        let odd = Book::read(r#"{"format":"cnc-craft-upkeep","data":{"machines":{"x":{"run":-5,"before":1e300,"tasks":[{"hours":-1}]}},"new":1}}"#).unwrap();
        assert_eq!((odd.machines["x"].run, odd.machines["x"].before, odd.machines["x"].tasks[0].hours), (0.0, 1e6, 0.0));
        b.jobs = vec![Job::default(); MOST_JOBS + 7];
        assert_eq!(Book::read(&b.text()).unwrap().jobs.len(), MOST_JOBS);
        // im Fenster geändert, während weiter gezählt wurde
        let mut edited = b.clone();
        edited.machines.get_mut("mill|a").unwrap().before = 40.0;
        edited.tools.get_mut("t").unwrap().limit = 6.0;
        b.add(&Part { who: who(), run: 100.0, ..Part::default() }, 5);
        b.take_edits(&edited);
        assert_eq!((b.machines["mill|a"].run, b.machines["mill|a"].before, b.tools["t"].limit), (112.5, 40.0, 6.0));
    }
}
