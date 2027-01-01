//! BEARBEITEN wie in der App: auswählen (Klick, Rahmen, Gruppen), verschieben, löschen, kopieren/einfügen, gruppieren,
//! drehen/spiegeln, ausrichten, Maße und Bahn-Art ändern, neue Formen (Linie, Rechteck, Kreis, Ellipse) – mit Rückgängig.
//! Die Rechnungen an den Formen kommen aus der App (core/src/shapes.rs), die Art eines Schritts für die
//! Verlauf-Leiste aus core/src/histkind.rs. Formen sind Welt-Pixel (mm × 2, Y nach oben) wie in der Datei.
use crate::histkind::{self, Kind};
use crate::bedtools::PlateTexts;
use crate::guides;
use crate::laserout;
use crate::laserview;
use crate::livevars::{self, Vars};
use crate::project::{not_shown, Project};
use crate::drawlayers;
use crate::shapes::{self, Bounds, Pt};
use crate::stepmem::{self, Kept};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Pan,
    Line,
    Rect,
    Circle,
    Ellipse,
    Polygon,
    Star,
    Slot,
    Ring,
    Arc,
    ArcCenter,
    // weitere Arten zu zeichnen (drawmore.rs)
    Free,
    Spiral,
    Arrow,
    Rect3,
    Circle3,
    Text,
    // Kurven (curvetools.rs)
    Pen,
    Node,
    Trim,
    Extend,
    Corner,
    Blend,
    // Messen (measure.rs)
    Measure,
    Dim,
    LineDim,
    Constrain,
}

/// alle Werkzeuge mit ihrem Namen wie in der App (data-tool)
const ALL: [(Tool, &str); 28] = [
    (Tool::Select, "select"),
    (Tool::Pan, "pan"),
    (Tool::Line, "line"),
    (Tool::Rect, "rect"),
    (Tool::Circle, "circle"),
    (Tool::Ellipse, "ellipse"),
    (Tool::Polygon, "polygon"),
    (Tool::Star, "star"),
    (Tool::Slot, "slot"),
    (Tool::Ring, "ring"),
    (Tool::Arc, "arc"),
    (Tool::ArcCenter, "arcCenter"),
    (Tool::Free, "free"),
    (Tool::Spiral, "spiral"),
    (Tool::Arrow, "arrow"),
    (Tool::Rect3, "rect3"),
    (Tool::Circle3, "circle3"),
    (Tool::Text, "text"),
    (Tool::Pen, "pen"),
    (Tool::Node, "node"),
    (Tool::Trim, "trim"),
    (Tool::Extend, "extend"),
    (Tool::Corner, "corner"),
    (Tool::Blend, "blend"),
    (Tool::Measure, "measure"),
    (Tool::Dim, "dim"),
    (Tool::LineDim, "lineDim"),
    (Tool::Constrain, "constrain"),
];

impl Tool {
    pub fn name(self) -> &'static str {
        ALL.iter().find(|(t, _)| *t == self).map_or("select", |(_, n)| n)
    }
    pub fn from_name(n: &str) -> Option<Tool> {
        ALL.iter().find(|(_, k)| *k == n).map(|(t, _)| *t)
    }
    /// Formen-Werkzeuge (Knopf „Formen“ links)
    pub fn draws(self) -> bool {
        matches!(self, Tool::Line | Tool::Rect | Tool::Circle | Tool::Ellipse | Tool::Polygon | Tool::Star | Tool::Slot | Tool::Ring | Tool::Arc | Tool::ArcCenter | Tool::Free | Tool::Spiral | Tool::Arrow | Tool::Rect3 | Tool::Circle3)
    }
    /// Knopf „Kurven“ links
    pub fn curves(self) -> bool {
        matches!(self, Tool::Pen | Tool::Node | Tool::Trim | Tool::Extend | Tool::Corner | Tool::Blend)
    }
    /// Knopf „Messen“ links
    pub fn measures(self) -> bool {
        matches!(self, Tool::Measure | Tool::Dim | Tool::LineDim | Tool::Constrain)
    }
}

/// Ein Bett, das ein Schritt gelöscht hat, mit allem, was dazugehört
#[derive(Clone, Default)]
struct Gone {
    /// Nummer vor dem Löschen
    at: usize,
    /// es war gerade zu sehen: Rückgängig zeigt es wieder
    shown: bool,
    /// Eintrag der Bett-Liste (Name, Maschinen-Art …)
    entry: Value,
    shapes: Vec<Value>,
    guides: Vec<guides::Guide>,
    /// seine Platten, stehen in den Einstellungen (bedtools.rs)
    plates: PlateTexts,
}

/// Alle Betten vor einer Änderung, die auch Betten löscht oder ihre Einträge ändert (`Editor::record_sheets`)
pub struct Sheets {
    active: usize,
    beds: Vec<Vec<Value>>,
    entries: Vec<Value>,
    guides: Vec<guides::Guide>,
}
impl Sheets {
    pub fn of(p: &Project) -> Self {
        Sheets { active: p.active, beds: p.beds.to_vec(), entries: p.bed_entries(), guides: guides::of(p) }
    }
}

/// Ein Schritt zum Rückgängigmachen: Formen des Betts vorher und nachher
#[derive(Default)]
pub struct Step {
    pub bed: usize,
    /// Zweiseitig: die Formen gehören zur Ansicht der Rückseite (die verdeckte Seite trägt dann `side: "back"`)
    back: bool,
    before: Kept,
    after: Kept,
    pub kind: Kind,
    pub n: usize,
    /// andere Betten, die derselbe Schritt geändert hat: (Bett, vorher, nachher) – wie die markierten Schritte von
    /// replaceSheets/move_tagged in src-ui/bedst.rs
    others: Vec<(usize, Kept, Kept)>,
    /// Felder der Datei vorher und nachher, wenn der Schritt sie geändert hat: Variablen (livevars.rs), Hilfslinien (guides.rs)
    data: Vec<(&'static str, Option<Value>, Option<Value>)>,
    /// Betten, die der Schritt hinten angelegt hat: Stelle und, solange sie zurückgenommen sind, ihr Eintrag der Bett-Liste
    added: Vec<(usize, Option<Value>)>,
    /// dieses Bett war vorher zu sehen (nur, wenn `bed` selbst ein neues ist)
    home: Option<usize>,
    /// Betten, die der Schritt gelöscht hat, der Reihe nach. Alle anderen Nummern im Schritt gelten danach
    gone: Vec<Gone>,
    /// Felder in der Bett-Liste, die er geändert hat: (Bett, Feld, vorher, nachher)
    fields: Vec<(usize, String, Option<Value>, Option<Value>)>,
}

/// Nummer eines Bettes, wenn die Betten `off` wegfallen; None = es ist selbst dabei
fn without(b: usize, off: impl Iterator<Item = usize> + Clone) -> Option<usize> {
    (!off.clone().any(|o| o == b)).then(|| b - off.filter(|o| *o < b).count())
}
/// Umkehrung: Nummer, bevor diese Betten wegfielen
fn with(b: usize, gone: &[Gone]) -> usize {
    gone.iter().fold(b, |b, g| b + usize::from(b >= g.at))
}
/// Feld eines Bettes zurück bzw. vor. Name, „Fertig“ und Art nur, wenn sie seitdem keiner geändert hat; die Aufteilung
/// (seamwin.rs) immer, denn sie gehört zu den Formen
fn put_field(p: &mut Project, bed: usize, key: &str, from: &Option<Value>, to: &Option<Value>) {
    if matches!(key, "split" | "piece") || p.bed_entry(bed).and_then(|b| b.get(key)) == from.as_ref() {
        p.set_bed_field(bed, key, to.clone());
    }
}

/// höchstens so viele Schritte (die ältesten fallen weg)
const MAX_STEPS: usize = 300;
/// so viel Speicher darf der Verlauf ungefähr brauchen; darüber fallen die ältesten Schritte weg, bis auf KEEP_STEPS
const MAX_BYTES: usize = 600 << 20;
const KEEP_STEPS: usize = 10;
impl Step {
    fn size(&self) -> usize {
        self.before.size() + self.after.size() + self.others.iter().map(|o| o.1.size() + o.2.size()).sum::<usize>()
    }
}
/// Einfügen: so weit neben dem Original (Welt-Pixel = 5 mm)
const PASTE_OFF: f64 = 10.0;

pub struct Editor {
    pub tool: Tool,
    /// ausgewählte Formen (Stellen im aktiven Bett)
    pub sel: BTreeSet<usize>,
    steps: Vec<Step>,
    /// Anzahl der gültigen Schritte (dahinter: zurückgenommen)
    pub pos: usize,
    clip: Vec<Value>,
    /// Punkte der Linie, die gerade gezeichnet wird
    pub line: Vec<[f64; 2]>,
    /// Verschieben: Formen vor dem Ziehen
    moving: Option<Vec<Value>>,
    pub seed: u64,
    /// Meldungen der verknüpften Kopien beim letzten Schritt (linked.rs), die App gibt sie aus
    pub notes: Vec<crate::editcmd::Msg>,
    /// Betten, die ein Schritt über mehrere Betten nicht mitnehmen konnte (dort seitdem geändert); die App meldet
    /// sie mit reimp.undoStuck
    pub stuck: Vec<usize>,
    /// so viele Betten lässt Rückgängig mindestens stehen, auch leere (Auftrag läuft, Platte schon benutzt)
    pub keep: usize,
    /// Rahmen der Auswahl: wird bei jedem Bild mehrmals gefragt, gerechnet wird nur nach einer Änderung (Beds::rev)
    frame: std::cell::RefCell<Option<(SelKey, Option<Bounds>)>>,
    /// bei diesem Stand war in der Auswahl nichts Ausgeblendetes oder Gesperrtes mehr (prune)
    pruned: Option<(SelKey, u64)>,
}

/// Woraus sich alles zur Auswahl ergibt: Inhalt der Betten, aktives Bett, ausgewählte Stellen
#[derive(Clone, PartialEq)]
pub struct SelKey(u64, usize, BTreeSet<usize>);

impl Editor {
    pub fn new(seed: u64) -> Self {
        Editor { tool: Tool::Select, sel: BTreeSet::new(), steps: Vec::new(), pos: 0, clip: Vec::new(), line: Vec::new(), moving: None, seed: seed | 1, notes: Vec::new(), stuck: Vec::new(), keep: 0, frame: Default::default(), pruned: None }
    }

    /// neue Datei: Verlauf und Auswahl leeren
    pub fn reset(&mut self) {
        self.steps.clear();
        self.pos = 0;
        self.sel.clear();
        self.line.clear();
        self.moving = None;
    }

    /// Ein anderes Projekt kommt (ptabs.rs): dieser Verlauf wartet. Zwischenablage und Werkzeug gelten weiter
    pub fn park(&mut self) -> Editor {
        self.line.clear();
        self.moving = None;
        let new = Editor { tool: self.tool, clip: self.clip.clone(), ..Editor::new(self.seed.rotate_left(13)) };
        std::mem::replace(self, new)
    }
    pub fn unpark(&mut self, e: Editor) {
        let (tool, clip) = (self.tool, std::mem::take(&mut self.clip));
        *self = Editor { tool, clip, ..e };
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Kennung wie newId() der App: 9 Zeichen aus 0-9 a-z
    pub fn new_id(&mut self) -> String {
        new_id(&mut self.seed)
    }

    /// ein Schritt im Verlauf für Änderungen, die schon gemacht sind (Regler beim Ziehen, ein Schritt beim Loslassen)
    pub fn record_since(&mut self, p: &mut Project, before: Vec<Value>) {
        self.record(p, before);
    }

    fn record(&mut self, p: &mut Project, before: Vec<Value>) {
        if stepmem::changed(&before, p.shapes()).is_some_and(|l| l.is_empty()) {
            return;
        }
        // Formeln, deren Wert von Hand geändert wurde, lösen
        self.release_formulas(p, p.active);
        // verknüpfte Kopien nachziehen, bevor es ein Schritt wird (wie checkpoint in src-ui/histst.rs)
        self.notes.extend(crate::linked::sync_after(p, &before));
        self.sync_patterns(p, p.active, &before);
        drawlayers::settle(p, p.active, &before);
        let opened = self.open_laser_view(p, &before);
        // gleich gebliebene Formen sagen nichts darüber, was der Schritt war
        let now = p.shapes();
        let ch = match stepmem::changed(&before, now) {
            Some(l) => histkind::classify(l.iter().map(|&i| &before[i]), l.iter().map(|&i| &now[i])),
            None => histkind::classify(&before, now),
        };
        let (before, after) = self.keep(p.active, &before, now);
        self.push(Step { bed: p.active, back: p.back_shown(p.active), before, after, kind: ch.kind, n: ch.n, data: opened, ..Step::default() });
    }

    /// Formen vorher und nachher merken; was sich nicht geändert hat, teilen sich die Schritte (stepmem.rs)
    fn keep(&self, bed: usize, before: &[Value], after: &[Value]) -> (Kept, Kept) {
        let last = self.steps[..self.pos].iter().rev().find_map(|s| if s.bed == bed { Some(&s.after) } else { s.others.iter().find(|o| o.0 == bed).map(|o| &o.2) });
        let before = Kept::of(before, last);
        let after = Kept::of(after, Some(&before));
        (before, after)
    }

    /// Ein Schritt hinten dran: was zurückgenommen war, ist damit weg
    fn push(&mut self, s: Step) {
        self.steps.truncate(self.pos);
        self.steps.push(s);
        self.pos = self.steps.len();
        self.thin(MAX_BYTES);
    }
    /// zu viele oder zu große Schritte: die ältesten weg
    fn thin(&mut self, bytes: usize) {
        let mut off = self.steps.len().saturating_sub(MAX_STEPS);
        let mut sum: usize = self.steps[off..].iter().map(Step::size).sum();
        while sum > bytes && self.steps.len() - off > KEEP_STEPS {
            sum -= self.steps[off].size();
            off += 1;
        }
        self.steps.drain(..off);
        self.pos = self.pos.saturating_sub(off);
    }

    /// Neues auf einer ausgeblendeten oder gesperrten Laser-Ebene öffnet sie (laserview::settle), im selben Schritt
    fn open_laser_view(&mut self, p: &mut Project, before: &[Value]) -> Vec<(&'static str, Option<Value>, Option<Value>)> {
        let Some((was, now)) = laserview::settle(p, before) else { return vec![] };
        self.notes.push(crate::editcmd::Msg::new("laser.view.opened"));
        vec![(laserview::KEY, was, now)]
    }

    /// Eine Änderung über mehrere Betten als EIN Schritt (`before` = alle Betten vorher; neu angelegte Betten waren leer).
    /// Rückgängig nimmt die anderen Betten mit, wenn sie seitdem gleich blieben (move_tagged in src-ui/bedst.rs).
    pub fn record_beds(&mut self, p: &mut Project, before: impl Into<Vec<Vec<Value>>>) {
        let before: Vec<Vec<Value>> = before.into();
        for i in 0..p.beds.len() {
            self.release_formulas(p, i);
        }
        let active = p.active;
        let was = |k: usize| before.get(k).cloned().unwrap_or_default();
        for k in (0..p.beds.len()).filter(|&k| k != active) {
            if p.beds[k] != was(k) {
                self.sync_patterns(p, k, &was(k));
                drawlayers::settle(p, k, &was(k));
            }
        }
        if (0..p.beds.len()).all(|k| k == active || p.beds[k] == was(k)) {
            self.record(p, was(active));
            return;
        }
        let here = was(active);
        self.notes.extend(crate::linked::sync_after(p, &here));
        self.sync_patterns(p, active, &here);
        drawlayers::settle(p, active, &here);
        let opened = self.open_laser_view(p, &here);
        self.push_beds(p, before, opened, Vec::new());
    }

    /// Die Formen liegen schon fertig auf ihren Betten (verschachtelt, Kacheln verteilt): ein Schritt über alle Betten samt
    /// den neu angelegten. An den Formen ändert er nichts
    pub fn record_moved(&mut self, p: &Project, before: impl Into<Vec<Vec<Value>>>) {
        self.push_beds(p, before.into(), Vec::new(), Vec::new());
    }

    /// Wie `record_moved`, wenn dabei auch Betten weggefallen sind (`gone` = ihre Nummern vorher) oder sich Einträge der
    /// Bett-Liste geändert haben (Aufteilung, Name …): „Großes Teil teilen“ (seamwin.rs), Bett löschen (bedtools.rs)
    pub fn record_sheets(&mut self, p: &Project, was: Sheets, gone: &[usize]) {
        let (mut before, mut entries, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for (i, (shapes, entry)) in was.beds.into_iter().zip(was.entries).enumerate() {
            if gone.contains(&i) {
                let guides = was.guides.iter().filter(|g| g.bed == i).cloned().collect();
                out.push(Gone { at: i, shown: i == was.active, entry, shapes, guides, plates: Vec::new() });
            } else {
                before.push(shapes);
                entries.push(entry);
            }
        }
        self.push_beds(p, before, Vec::new(), out);
        if gone.contains(&was.active) {
            self.sel.clear();
            self.line.clear();
            self.moving = None;
        }
        let Some(s) = self.steps.last_mut() else { return };
        // ein leeres Bett gelöscht
        if s.n == 0 && !gone.is_empty() {
            s.kind = Kind::Del;
        }
        for (i, now) in p.bed_entries().iter().enumerate() {
            let fresh = json!({ "name": "", "done": false, "mode": now["mode"] });
            let old = entries.get(i).unwrap_or(&fresh);
            let keys: BTreeSet<&String> = [old, now].into_iter().filter_map(Value::as_object).flat_map(|o| o.keys()).filter(|k| *k != "n").collect();
            for k in keys.into_iter().filter(|k| old.get(k.as_str()) != now.get(k.as_str())) {
                s.fields.push((i, k.clone(), old.get(k.as_str()).cloned(), now.get(k.as_str()).cloned()));
            }
        }
    }

    fn push_beds(&mut self, p: &Project, mut before: Vec<Vec<Value>>, data: Vec<(&'static str, Option<Value>, Option<Value>)>, gone: Vec<Gone>) {
        let (active, old) = (p.active, before.len());
        before.resize(p.beds.len().max(old), Vec::new());
        let ch = histkind::classify(before.iter().chain(gone.iter().map(|g| &g.shapes)).flatten(), p.beds.iter().flatten());
        let here = std::mem::take(&mut before[active]);
        let others = before.into_iter().enumerate().filter(|(k, was)| *k != active && p.beds.get(*k).is_some_and(|b| b != was))
            .map(|(k, was)| {
                let (was, now) = self.keep(k, &was, &p.beds[k]);
                (k, was, now)
            })
            .collect();
        let added = (old..p.beds.len()).map(|k| (k, None)).collect();
        let (before, after) = self.keep(active, &here, p.shapes());
        self.push(Step { bed: active, back: p.back_shown(active), before, after, kind: ch.kind, n: ch.n, others, data, added, home: None, gone, fields: Vec::new() });
    }

    /// Der letzte Schritt zeigt ein neues Bett: Rückgängig führt zu diesem zurück
    pub fn came_from(&mut self, bed: usize) {
        if let Some(s) = self.pos.checked_sub(1).and_then(|i| self.steps.get_mut(i)) {
            s.home = Some(bed).filter(|b| *b != s.bed);
        }
    }

    /// Verlauf beiseitelegen: was danach kommt, wird mit `squash` zu höchstens EINEM Schritt (ein Aufruf über MCP)
    pub fn set_aside(&mut self) -> (Vec<Step>, usize) {
        (std::mem::take(&mut self.steps), std::mem::take(&mut self.pos))
    }
    /// alles seit `set_aside` vergessen (der Aufruf ist gescheitert, die Zeichnung ist wieder wie vorher)
    pub fn reset_steps(&mut self) {
        self.steps.clear();
        self.pos = 0;
    }
    /// alten Verlauf zurück; was seit `set_aside` dazukam, als ein Schritt hinten dran
    pub fn squash(&mut self, old: (Vec<Step>, usize)) {
        let mut new = std::mem::take(&mut self.steps);
        new.truncate(self.pos);
        (self.steps, self.pos) = old;
        let Some(last) = new.last() else { return };
        // Betten gelöscht: davor und danach gelten andere Nummern, die Schritte bleiben einzeln
        if new.len() > 1 && new.iter().any(|s| !s.gone.is_empty() || !s.fields.is_empty()) {
            self.steps.truncate(self.pos);
            self.steps.append(&mut new);
            self.pos = self.steps.len();
            self.thin(MAX_BYTES);
            return;
        }
        let (bed, back) = (last.bed, last.back);
        let one = if new.len() == 1 { new.pop() } else { None }.unwrap_or_else(|| {
            let mut beds: Vec<(usize, Kept, Kept)> = Vec::new();
            let mut data: Vec<(&'static str, Option<Value>, Option<Value>)> = Vec::new();
            let (mut added, mut home) = (Vec::new(), None);
            for s in new {
                added.extend(s.added);
                home = home.or(s.home);
                for (b, was, now) in std::iter::once((s.bed, s.before, s.after)).chain(s.others) {
                    match beds.iter_mut().find(|x| x.0 == b) {
                        Some(x) => x.2 = now,
                        None => beds.push((b, was, now)),
                    }
                }
                for (k, was, now) in s.data {
                    match data.iter_mut().find(|x| x.0 == k) {
                        Some(x) => x.2 = now,
                        None => data.push((k, was, now)),
                    }
                }
            }
            let all = |after: bool| beds.iter().flat_map(|b| if after { b.2.open() } else { b.1.open() }).collect::<Vec<Value>>();
            let ch = histkind::classify(&all(false), &all(true));
            let (before, after) = beds.iter().position(|b| b.0 == bed).map(|i| beds.remove(i)).map(|b| (b.1, b.2)).unwrap_or_default();
            beds.retain(|b| b.1 != b.2);
            Step { bed, back, before, after, kind: ch.kind, n: ch.n, others: beds, data, added, home, ..Step::default() }
        });
        self.push(one);
    }

    /// Maße haben Formen ohne eigenen Schritt bewegt (measure.rs): Kopien der Muster mitnehmen
    pub fn refresh_patterns(&mut self, p: &mut Project, before: Option<&[Value]>) {
        let bed = p.active;
        crate::patterns::refresh(&mut p.beds[bed], before, &mut self.seed);
    }

    /// Muster nachziehen (patterns.rs); die Auswahl bleibt an denselben Formen
    fn sync_patterns(&mut self, p: &mut Project, bed: usize, before: &[Value]) {
        if !p.beds[bed].iter().any(|s| s.get(crate::patterns::ARR).is_some()) {
            return;
        }
        let was = p.beds[bed].clone();
        let chosen: Vec<Value> = self.sel.iter().filter_map(|&i| was.get(i)).map(|s| s["id"].clone()).collect();
        self.notes.extend(crate::patterns::sync(&mut p.beds[bed], before, &mut self.seed));
        if p.beds[bed] == was {
            return;
        }
        if bed == p.active {
            crate::editcmd::select_ids(&p.beds[bed], &mut self.sel, &chosen);
            // verknüpfte Kopien von Teilen des Musters
            self.notes.extend(crate::linked::sync_after(p, before));
        }
    }

    fn release_formulas(&mut self, p: &mut Project, bed: usize) {
        if !p.beds[bed].iter().any(livevars::bound) {
            return;
        }
        let vars = Vars::of(p);
        let n = livevars::release(&mut p.beds[bed], &vars);
        if n > 0 {
            self.notes.push(crate::editcmd::Msg::nums("nat.var.released", &[("n", n as f64)]));
        }
    }

    /// Variablen des Projekts ersetzen; alle Formeln auf allen Betten rechnen neu. Ein Schritt.
    /// `gone` = gelöschte Variable: Formeln damit fallen weg, die Maße bleiben
    pub fn set_vars(&mut self, p: &mut Project, list: &[livevars::Var], gone: Option<&str>) {
        let was = p.data.get(livevars::VARS).cloned();
        let before = p.beds.clone();
        livevars::store(&mut p.data, list);
        let now = p.data.get(livevars::VARS).cloned();
        if was == now {
            return;
        }
        let vars = Vars::of(p);
        // Hilfslinien mit Formeln wandern mit
        let lines = p.data.get(guides::KEY).cloned();
        let mut g = guides::of(p);
        if g.iter().any(|g| g.fx.is_some()) {
            guides::enforce(&mut g, &vars, gone);
            put_data(p, guides::KEY, &guides::to_value(&g));
        }
        for b in p.beds.iter_mut() {
            if let Some(n) = gone {
                livevars::forget(b, n);
            }
            livevars::enforce(b, &vars);
            crate::patterns::enforce(b, &vars, gone, &mut self.seed);
        }
        let recorded = *p.beds != *before;
        self.record_beds(p, before);
        if !recorded {
            // keine Form betroffen: trotzdem ein Schritt, damit Rückgängig die Variable zurückholt
            self.push_empty(p);
        }
        let s = &mut self.steps[self.pos - 1];
        s.data.push((livevars::VARS, was, now));
        let moved = p.data.get(guides::KEY).cloned();
        if lines != moved {
            s.data.push((guides::KEY, lines, moved));
        }
    }

    /// Schritt, der nur Felder der Datei ändert und keine Form
    fn push_empty(&mut self, p: &Project) {
        let (before, after) = self.keep(p.active, p.shapes(), p.shapes());
        self.push(Step { bed: p.active, back: p.back_shown(p.active), before, after, ..Step::default() });
    }

    /// Hilfslinien des Projekts ersetzen (guides.rs). Ein Schritt, wenn sich etwas ändert
    pub fn set_guides(&mut self, p: &mut Project, list: &[guides::Guide]) {
        let was = p.data.get(guides::KEY).cloned();
        let now = guides::to_value(list);
        if was == now {
            return;
        }
        put_data(p, guides::KEY, &now);
        self.push_empty(p);
        self.steps[self.pos - 1].data.push((guides::KEY, was, now));
    }

    /// Haken „Lasern“ an einer Laser-Ebene (laserout.rs). Ein Schritt, wenn sich etwas ändert
    pub fn set_laser_out(&mut self, p: &mut Project, id: &str, on: bool) {
        let was = p.data.get(laserout::KEY).cloned();
        let now = laserout::with(p, id, on);
        if was == now {
            return;
        }
        put_data(p, laserout::KEY, &now);
        self.push_empty(p);
        self.steps[self.pos - 1].data.push((laserout::KEY, was, now));
    }

    /// Auge und Schloss der Laser-Ebenen (laserview::with). Ein Schritt; die Deckkraft ist keiner (App::laser_fade)
    pub fn set_laser_view(&mut self, p: &mut Project, now: Option<Value>) {
        let was = p.data.get(laserview::KEY).cloned();
        if was == now {
            return;
        }
        put_data(p, laserview::KEY, &now);
        self.push_empty(p);
        self.steps[self.pos - 1].data.push((laserview::KEY, was, now));
    }

    /// Formel an ein Maß-Feld der Auswahl (x, y, w, h)
    pub fn bind(&mut self, p: &mut Project, at: [f64; 2], key: &str, text: &str, keep: bool) -> Result<(), livevars::No> {
        let vars = Vars::of(p);
        let mut r = Ok(());
        self.change(p, |shapes, sel, _| r = livevars::bind(shapes, sel, &vars, at, key, text, keep));
        r
    }

    /// Formel an die Frästiefe aller ausgewählten Formen
    pub fn bind_depth(&mut self, p: &mut Project, text: &str) -> Result<(), livevars::No> {
        let vars = Vars::of(p);
        let mut r = Ok(());
        self.change(p, |shapes, sel, _| r = livevars::bind_depth(shapes, sel, &vars, text));
        r
    }

    /// die anderen Betten eines Schritts mitnehmen (nur, wo sie noch so sind wie danach bzw. davor)
    fn move_others(&mut self, p: &mut Project, i: usize, back: bool) {
        let s = &self.steps[i];
        for (k, before, after) in &s.others {
            let (from, to) = if back { (after, before) } else { (before, after) };
            match p.beds.get_mut(*k) {
                Some(b) if from.is(b) => to.put_back(b),
                _ => {
                    if !self.stuck.contains(k) {
                        self.stuck.push(*k);
                    }
                }
            }
        }
    }

    /// eine Änderung an den Formen des aktiven Betts, als ein Schritt
    pub(crate) fn change(&mut self, p: &mut Project, f: impl FnOnce(&mut Vec<Value>, &mut BTreeSet<usize>, &mut u64)) {
        let before = p.shapes().to_vec();
        f(p.shapes_mut(), &mut self.sel, &mut self.seed);
        // ausgeblendete und gesperrte Ebenen (drawlayers.rs) ändert kein Befehl
        let kept = drawlayers::guard(&before, p.shapes_mut());
        if kept > 0 {
            self.notes.push(crate::editcmd::Msg::nums("nat.dl.kept", &[("n", kept as f64)]));
        }
        self.sel.retain(|&i| i < p.shapes().len());
        self.record(p, before);
        self.prune(p);
    }

    /// Ausgeblendetes und Gesperrtes aus der Auswahl nehmen (auch jedes Bild, für Befehle, die selbst auswählen)
    pub fn prune(&mut self, p: &Project) {
        let turn = crate::laserview::turn();
        if self.sel.is_empty() || self.pruned.as_ref().is_some_and(|(k, t)| *t == turn && self.is_key(p, k)) {
            return;
        }
        self.sel.retain(|&i| p.shapes().get(i).is_none_or(drawlayers::free));
        self.pruned = Some((self.key(p), turn));
    }

    /// Zeichen-Ebenen des Projekts ersetzen. Ein Schritt
    pub fn set_layers(&mut self, p: &mut Project, list: &[drawlayers::Layer]) {
        self.layer_step(p, |_, _| list.to_vec());
    }

    /// Ebenen aus DXF/SVG übernehmen. Ein Schritt
    pub fn file_layers(&mut self, p: &mut Project, first: &str) {
        self.layer_step(p, |p, seed| drawlayers::from_file(p, first, seed));
    }

    /// Liste und Formen in einem Schritt ändern; `f` gibt die neue Liste
    pub fn layer_step(&mut self, p: &mut Project, f: impl FnOnce(&mut Project, &mut u64) -> Vec<drawlayers::Layer>) {
        let was = p.data.get(drawlayers::KEY).cloned();
        let before = p.beds.clone();
        let list = f(p, &mut self.seed);
        drawlayers::replace(p, &list);
        let now = p.data.get(drawlayers::KEY).cloned();
        let recorded = *p.beds != *before;
        if !recorded && was == now {
            return;
        }
        self.record_beds(p, before);
        if !recorded {
            self.push_empty(p);
        }
        self.steps[self.pos - 1].data.push((drawlayers::KEY, was, now));
        self.prune(p);
    }

    /// Auswahl auf eine Ebene legen
    pub fn to_layer(&mut self, p: &mut Project, id: &str) {
        self.change(p, |shapes, sel, _| drawlayers::put(shapes, sel, id));
    }

    pub fn can_undo(&self) -> bool {
        self.pos > 0
    }
    pub fn can_redo(&self) -> bool {
        self.pos < self.steps.len()
    }

    /// Betten, die der Verlauf auf dem Weg zu diesem Stand zeigt, mit ihren heutigen Nummern (was es gerade nicht gibt,
    /// liegt hinter dem letzten Bett oder fehlt)
    pub fn beds_on_way(&self, to: usize) -> Vec<usize> {
        let (to, pos) = (to.min(self.steps.len()), self.pos);
        let (mut out, mut past): (Vec<usize>, Vec<&[Gone]>) = (Vec::new(), Vec::new());
        let of = |s: &Step| std::iter::once(s.bed).chain(s.home).collect::<Vec<_>>();
        for s in self.steps[to.min(pos)..pos].iter().rev() {
            out.extend(of(s).into_iter().rev().filter_map(|b| past.iter().rev().try_fold(b, |b, g| without(b, g.iter().map(|g| g.at)))));
            past.push(&s.gone);
        }
        out.reverse();
        for s in &self.steps[pos..to.max(pos)] {
            past.push(&s.gone);
            out.extend(of(s).into_iter().map(|b| past.iter().rev().fold(b, |b, g| with(b, g))));
        }
        out
    }
    /// Betten, die auf dem Weg dahin wiederkommen: Stelle und Eintrag der Bett-Liste
    pub fn beds_back(&self, to: usize) -> impl Iterator<Item = (usize, &Value)> {
        let (to, pos) = (to.min(self.steps.len()), self.pos);
        let again = self.steps[pos..to.max(pos)].iter().flat_map(|s| s.added.iter()).filter_map(|(i, e)| Some((*i, e.as_ref()?)));
        again.chain(self.steps[to.min(pos)..pos].iter().flat_map(|s| s.gone.iter()).map(|g| (g.at, &g.entry)))
    }
    /// ändern sich auf dem Weg dahin die Nummern der Betten, weil gelöschte wiederkommen oder wieder verschwinden?
    pub fn moves_beds(&self, to: usize) -> bool {
        let to = to.min(self.steps.len());
        self.steps[to.min(self.pos)..to.max(self.pos)].iter().any(|s| !s.gone.is_empty())
    }
    /// Betten, die Schritt k gelöscht hat (Nummern davor, der Reihe nach), mit Platz für ihre Platten
    pub fn gone_beds(&mut self, k: usize) -> Vec<(usize, &mut PlateTexts)> {
        self.steps.get_mut(k).map(|s| s.gone.iter_mut().map(|g| (g.at, &mut g.plates)).collect()).unwrap_or_default()
    }
    /// das vorderste Bett, das auf dem Weg zurück verschwinden kann
    pub fn beds_going(&self, to: usize) -> Option<usize> {
        self.steps[to.min(self.pos)..self.pos].iter().flat_map(|s| s.added.iter()).map(|a| a.0).min()
    }
    pub fn undo(&mut self, p: &mut Project) -> bool {
        // ein Bett, das es nicht gibt, darf nie ein anderes überschreiben
        if self.pos == 0 || self.steps[self.pos - 1].bed >= p.beds.len() {
            return false;
        }
        self.pos -= 1;
        self.move_others(p, self.pos, true);
        let s = &self.steps[self.pos];
        p.set_active(s.bed);
        p.set_back_flag(s.bed, s.back);
        s.before.put_back(p.shapes_mut());
        for (k, was, _) in &s.data {
            put_data(p, k, was);
        }
        for (b, k, was, now) in &s.fields {
            put_field(p, *b, k, now, was);
        }
        let layers = s.data.iter().any(|d| d.0 == drawlayers::KEY);
        // Kopien folgen erst, wenn alle Betten wieder da sind: ihr Original kann auf einem gelöschten liegen
        self.take_added(p, self.pos);
        self.put_gone(p, self.pos);
        crate::linked::refresh_shown(p);
        if layers {
            drawlayers::restamp(p);
        }
        self.sel.clear();
        true
    }

    /// Zurückgenommen: die Betten, die der Schritt angelegt hat, wieder weg – von hinten, solange sie leer sind
    fn take_added(&mut self, p: &mut Project, i: usize) {
        let s = &mut self.steps[i];
        for (at, entry) in s.added.iter_mut().rev() {
            if *at + 1 != p.beds.len() || *at < self.keep.max(1) || !p.beds[*at].is_empty() {
                break;
            }
            *entry = Some(p.take_last_bed());
        }
        if s.bed >= p.beds.len() {
            p.set_active(s.home.unwrap_or(0));
        }
    }
    /// Zurückgenommen: die Betten, die der Schritt gelöscht hat, wieder an ihre Stelle
    fn put_gone(&mut self, p: &mut Project, i: usize) {
        for g in &mut self.steps[i].gone {
            p.insert_bed(g.at, std::mem::take(&mut g.entry), std::mem::take(&mut g.shapes));
            guides::bed_back(p, g.at, &g.guides);
        }
        if let Some(g) = self.steps[i].gone.iter().find(|g| g.shown) {
            p.set_active(g.at);
        }
    }
    /// Wiederholt: diese Betten wieder weg
    fn take_gone(&mut self, p: &mut Project, i: usize) {
        for g in self.steps[i].gone.iter_mut().rev() {
            g.entry = p.bed_entry(g.at).cloned().unwrap_or_default();
            g.guides = guides::of(p).into_iter().filter(|l| l.bed == g.at).collect();
            g.shapes = std::mem::take(&mut p.beds[g.at]);
            p.remove_bed(g.at);
        }
    }
    /// Wiederholt: diese Betten wieder her, an dieselbe Stelle
    fn put_added(&mut self, p: &mut Project, i: usize) {
        for (at, entry) in &mut self.steps[i].added {
            if let Some(e) = entry.take().filter(|_| p.beds.len() <= *at) {
                p.put_bed(e);
            }
        }
    }

    pub fn redo(&mut self, p: &mut Project) -> bool {
        if self.pos >= self.steps.len() {
            return false;
        }
        if self.steps[self.pos].gone.iter().any(|g| g.at >= p.beds.len()) {
            return false;
        }
        self.take_gone(p, self.pos);
        self.put_added(p, self.pos);
        if self.steps[self.pos].bed >= p.beds.len() {
            return false;
        }
        self.move_others(p, self.pos, false);
        let s = &self.steps[self.pos];
        p.set_active(s.bed);
        p.set_back_flag(s.bed, s.back);
        s.after.put_back(p.shapes_mut());
        for (k, _, now) in &s.data {
            put_data(p, k, now);
        }
        for (b, k, was, now) in &s.fields {
            put_field(p, *b, k, was, now);
        }
        crate::linked::refresh_shown(p);
        if s.data.iter().any(|d| d.0 == drawlayers::KEY) {
            drawlayers::restamp(p);
        }
        self.pos += 1;
        self.sel.clear();
        true
    }

    /// Klick in der Verlauf-Leiste: bis zu diesem Stand vor- oder zurückgehen
    pub fn jump(&mut self, p: &mut Project, to: usize) {
        while self.pos > to && self.undo(p) {}
        while self.pos < to.min(self.steps.len()) && self.redo(p) {}
    }

    // ------------------------------------------------------------------ Auswahl

    /// Formen zu den Stellen samt ihren Gruppen (wie with_group_members in src-ui/selst.rs)
    pub fn with_groups(p: &Project, set: &BTreeSet<usize>) -> BTreeSet<usize> {
        let groups: BTreeSet<&str> = set.iter().filter_map(|&i| p.shapes().get(i)?.get("groupId")?.as_str()).filter(|g| !g.is_empty()).collect();
        let mut out = set.clone();
        if !groups.is_empty() {
            for (i, s) in p.shapes().iter().enumerate() {
                if s.get("groupId").and_then(|g| g.as_str()).is_some_and(|g| groups.contains(g)) && !untouchable(s) {
                    out.insert(i);
                }
            }
        }
        out
    }

    /// Klick mit dem Auswahl-Werkzeug (Shift = dazu/weg, Alt = nur dieses Teil einer Gruppe)
    pub fn click(&mut self, p: &Project, hit: Option<usize>, shift: bool, alt: bool) {
        let Some(i) = hit else {
            if !shift {
                self.sel.clear();
            }
            return;
        };
        let one: BTreeSet<usize> = [i].into();
        let ids = if alt { one } else { Self::with_groups(p, &one) };
        if shift {
            if ids.iter().all(|j| self.sel.contains(j)) {
                self.sel.retain(|j| !ids.contains(j));
            } else {
                self.sel.extend(ids);
            }
        } else if !self.sel.contains(&i) {
            self.sel = ids;
        }
    }

    /// Rahmen aufziehen: links → rechts = ganz drin, rechts → links = berührt
    pub fn band(&mut self, p: &Project, a: [f64; 2], b: [f64; 2], shift: bool) {
        let r = Bounds { min_x: a[0].min(b[0]), min_y: a[1].min(b[1]), max_x: a[0].max(b[0]), max_y: a[1].max(b[1]) };
        let inside = b[0] >= a[0];
        let mut got = BTreeSet::new();
        for (i, s) in p.shapes().iter().enumerate() {
            if untouchable(s) {
                continue;
            }
            let Some(sb) = shapes::shape_bounds(s) else { continue };
            let hit = if inside {
                sb.min_x >= r.min_x && sb.max_x <= r.max_x && sb.min_y >= r.min_y && sb.max_y <= r.max_y
            } else {
                sb.max_x >= r.min_x && sb.min_x <= r.max_x && sb.max_y >= r.min_y && sb.min_y <= r.max_y && touches(s, &r)
            };
            if hit {
                got.insert(i);
            }
        }
        let got = Self::with_groups(p, &got);
        if !shift {
            self.sel.clear();
        }
        self.sel.extend(got);
    }

    pub fn select_all(&mut self, p: &Project) {
        self.sel = p.shapes().iter().enumerate().filter(|(_, s)| !untouchable(s)).map(|(i, _)| i).collect();
    }

    pub fn selected<'a>(&self, p: &'a Project) -> Vec<&'a Value> {
        self.sel.iter().filter_map(|&i| p.shapes().get(i)).collect()
    }

    /// Rahmen der Auswahl
    pub fn bounds(&self, p: &Project) -> Option<Bounds> {
        let mut m = self.frame.borrow_mut();
        match &*m {
            Some((k, b)) if self.is_key(p, k) => *b,
            _ => {
                let b = shapes::bounds_of(self.selected(p));
                *m = Some((self.key(p), b));
                b
            }
        }
    }
    /// Merker für alles, was nur von den Formen und der Auswahl abhängt
    pub fn key(&self, p: &Project) -> SelKey {
        SelKey(p.beds.rev(), p.active, self.sel.clone())
    }
    pub fn is_key(&self, p: &Project, k: &SelKey) -> bool {
        k.0 == p.beds.rev() && k.1 == p.active && k.2 == self.sel
    }

    // ------------------------------------------------------------------ Verschieben mit der Maus

    /// werden gerade Formen gezogen?
    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }
    pub fn begin_move(&mut self, p: &Project) {
        self.moving = Some(p.shapes().to_vec());
    }
    /// um (dx, dy) Welt-Pixel gegenüber dem Anfang des Ziehens
    pub fn move_by(&mut self, p: &mut Project, dx: f64, dy: f64) {
        let Some(orig) = &self.moving else { return };
        let sel = self.sel.clone();
        let shapes = p.shapes_mut();
        for i in sel {
            if let (Some(o), Some(s)) = (orig.get(i), shapes.get_mut(i)) {
                let mut n = o.clone();
                shapes::translate_shape(&mut n, dx, dy);
                *s = n;
            }
        }
    }
    /// Gegenstück zu take_moving (selgrip.rs rechnet aus dem Stand vor dem Ziehen)
    pub fn put_moving(&mut self, orig: Vec<Value>) {
        self.moving = Some(orig);
    }
    /// Formen vor dem Ziehen herausgeben, ohne einen Schritt einzutragen (bedgrid.rs trägt Ziehen + Umlegen als einen ein)
    pub fn take_moving(&mut self) -> Option<Vec<Value>> {
        self.moving.take()
    }
    pub fn end_move(&mut self, p: &mut Project) {
        if let Some(before) = self.moving.take() {
            self.record(p, before);
        }
    }

    // ------------------------------------------------------------------ Befehle

    pub fn delete(&mut self, p: &mut Project) {
        if self.sel.is_empty() {
            return;
        }
        self.change(p, |shapes, sel, _| {
            for &i in sel.iter().rev() {
                if i < shapes.len() {
                    shapes.remove(i);
                }
            }
            sel.clear();
        });
    }

    /// liegt etwas in der Zwischenablage?
    pub fn has_clip(&self) -> bool {
        !self.clip.is_empty()
    }

    pub fn copy(&mut self, p: &Project) -> usize {
        self.clip = self.selected(p).into_iter().cloned().collect();
        self.clip.len()
    }

    /// Kopien mit neuen Kennungen (Gruppen bleiben zusammen, bekommen aber eine neue Gruppe), etwas versetzt
    pub fn paste(&mut self, p: &mut Project) -> usize {
        if self.clip.is_empty() {
            return 0;
        }
        let clip = self.clip.clone();
        self.change(p, |shapes, sel, seed| {
            let copies = copies_of(&clip, seed, PASTE_OFF, -PASTE_OFF);
            let start = shapes.len();
            shapes.extend(copies);
            *sel = (start..shapes.len()).collect();
        });
        // nächstes Einfügen wieder ein Stück weiter
        for s in self.clip.iter_mut() {
            shapes::translate_shape(s, PASTE_OFF, -PASTE_OFF);
        }
        clip.len()
    }

    pub fn group(&mut self, p: &mut Project) {
        if self.sel.len() < 2 {
            return;
        }
        let gid = format!("grp-{}", self.new_id());
        self.change(p, |shapes, sel, _| {
            for &i in sel.iter() {
                if let Some(o) = shapes.get_mut(i).and_then(|s| s.as_object_mut()) {
                    o.insert("groupId".into(), gid.clone().into());
                }
            }
        });
    }

    pub fn ungroup(&mut self, p: &mut Project) {
        self.change(p, |shapes, sel, _| {
            for &i in sel.iter() {
                if let Some(o) = shapes.get_mut(i).and_then(|s| s.as_object_mut()) {
                    o.remove("groupId");
                }
            }
        });
    }

    /// Drehen/Spiegeln um die Mitte der Auswahl (transform_selection in src-ui/edcmd.rs)
    pub fn transform(&mut self, p: &mut Project, name: &str) {
        let Some(b) = self.bounds(p) else { return };
        let (x, y) = ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
        let op = match name {
            "mirrorH" => json!({ "kind": "scale", "ox": x, "oy": y, "sx": -1, "sy": 1 }),
            "mirrorV" => json!({ "kind": "scale", "ox": x, "oy": y, "sx": 1, "sy": -1 }),
            "rotateLeft" => json!({ "kind": "rotate", "cx": x, "cy": y, "angle": std::f64::consts::FRAC_PI_2 }),
            "rotateRight" => json!({ "kind": "rotate", "cx": x, "cy": y, "angle": -std::f64::consts::FRAC_PI_2 }),
            _ => return,
        };
        self.apply_op(p, &op);
    }

    /// Drehen um den Bezugspunkt der Auswahl, Grad (positiv = gegen den Uhrzeigersinn)
    pub fn rotate_by(&mut self, p: &mut Project, at: [f64; 2], deg: f64) {
        let Some(b) = self.bounds(p) else { return };
        if !deg.is_finite() || deg == 0.0 {
            return;
        }
        let op = json!({ "kind": "rotate", "cx": along(b.min_x, b.max_x, at[0]), "cy": along(b.min_y, b.max_y, at[1]), "angle": deg.to_radians() });
        self.apply_op(p, &op);
    }

    /// Bezugspunkt der Auswahl auf (x, y) in mm; `at` = Anteil von links und von unten (0, 0,5 oder 1)
    pub fn set_pos(&mut self, p: &mut Project, at: [f64; 2], x_mm: Option<f64>, y_mm: Option<f64>) {
        let Some(b) = self.bounds(p) else { return };
        let k = crate::project::MM_TO_PX;
        let dx = x_mm.map_or(0.0, |x| x * k - along(b.min_x, b.max_x, at[0]));
        let dy = y_mm.map_or(0.0, |y| y * k - along(b.min_y, b.max_y, at[1]));
        let drop: Vec<&str> = [("x", x_mm.is_some()), ("y", y_mm.is_some())].iter().filter(|k| k.1).map(|k| k.0).collect();
        if dx.is_finite() && dy.is_finite() {
            self.apply_typed(p, (dx != 0.0 || dy != 0.0).then(|| json!({ "kind": "translate", "dx": dx, "dy": dy })), &drop);
        }
    }

    /// Breite/Höhe der Auswahl in mm; der Bezugspunkt `at` bleibt stehen;
    /// `keep` = Seitenverhältnis halten
    pub fn set_size(&mut self, p: &mut Project, at: [f64; 2], w_mm: Option<f64>, h_mm: Option<f64>, keep: bool) {
        let Some(b) = self.bounds(p) else { return };
        let k = crate::project::MM_TO_PX;
        let (w, h) = (b.max_x - b.min_x, b.max_y - b.min_y);
        if w_mm.is_some_and(|v| v <= 0.0) || h_mm.is_some_and(|v| v <= 0.0) {
            return;
        }
        let mut sx = w_mm.filter(|_| w > 1e-9).map_or(1.0, |v| v * k / w);
        let mut sy = h_mm.filter(|_| h > 1e-9).map_or(1.0, |v| v * k / h);
        if keep {
            if w_mm.is_some() {
                sy = sx;
            } else {
                sx = sy;
            }
        }
        if !(sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0) {
            return;
        }
        let drop: Vec<&str> = [("w", w_mm.is_some() || keep), ("h", h_mm.is_some() || keep)].iter().filter(|k| k.1).map(|k| k.0).collect();
        self.apply_typed(p, (sx != 1.0 || sy != 1.0).then(|| json!({ "kind": "scale", "ox": along(b.min_x, b.max_x, at[0]), "oy": along(b.min_y, b.max_y, at[1]), "sx": sx, "sy": sy })), &drop);
    }

    /// Getippte Zahl: die Formel dieses Felds fällt weg, die übrigen Formeln der Form gelten weiter
    fn apply_typed(&mut self, p: &mut Project, op: Option<Value>, drop: &[&str]) {
        let has = self.sel.iter().any(|&i| p.shapes().get(i).is_some_and(livevars::bound));
        if !has {
            if let Some(op) = op {
                self.apply_op(p, &op);
            }
            return;
        }
        let vars = Vars::of(p);
        self.change(p, |shapes, sel, _| {
            let idx: Vec<usize> = sel.iter().copied().filter(|&i| i < shapes.len()).collect();
            for &i in &idx {
                for k in drop {
                    livevars::drop_key(&mut shapes[i], k);
                }
            }
            let list: Vec<Value> = idx.iter().map(|&i| shapes[i].clone()).collect();
            if let Some(Ok(out)) = op.map(|op| shapes::transform(&list, &op)).filter(|r| r.as_ref().is_ok_and(|o| o.len() == idx.len())) {
                for (s, &i) in out.into_iter().zip(&idx) {
                    shapes[i] = s;
                }
            }
            livevars::enforce(shapes, &vars);
        });
    }

    fn apply_op(&mut self, p: &mut Project, op: &Value) {
        let idx: Vec<usize> = self.sel.iter().copied().collect();
        let list: Vec<Value> = idx.iter().filter_map(|&i| p.shapes().get(i).cloned()).collect();
        let Ok(out) = shapes::transform(&list, op) else { return };
        if out.len() != idx.len() {
            return;
        }
        self.change(p, |shapes, _, _| {
            for (k, &i) in idx.iter().enumerate() {
                shapes[i] = out[k].clone();
            }
        });
    }

    /// Ausrichten (align in src-ui/edcmd.rs): ein Teil am Bett, mehrere an der Auswahl; Gruppen zählen als ein Teil
    pub fn align(&mut self, p: &mut Project, kind: &str) {
        if self.sel.is_empty() {
            return;
        }
        let units = units(p, &self.sel);
        let k = crate::project::MM_TO_PX;
        let (rx0, ry0, rx1, ry1) = if units.len() == 1 {
            (0.0, 0.0, p.bed[0] * k, p.bed[1] * k)
        } else {
            let Some(b) = self.bounds(p) else { return };
            (b.min_x, b.min_y, b.max_x, b.max_y)
        };
        let mut moves = Vec::new();
        for members in units {
            let list: Vec<Value> = members.iter().filter_map(|&i| p.shapes().get(i).cloned()).collect();
            let Some(b) = shapes::group_bounds(&list) else { continue };
            let (mut dx, mut dy) = (0.0, 0.0);
            match kind {
                "alignLeft" => dx = rx0 - b.min_x,
                "alignRight" => dx = rx1 - b.max_x,
                "alignCenterH" => dx = (rx0 + rx1) / 2.0 - (b.min_x + b.max_x) / 2.0,
                "alignBottom" => dy = ry0 - b.min_y,
                "alignTop" => dy = ry1 - b.max_y,
                "alignCenterV" => dy = (ry0 + ry1) / 2.0 - (b.min_y + b.max_y) / 2.0,
                _ => {}
            }
            if dx != 0.0 || dy != 0.0 {
                moves.push((members, dx, dy));
            }
        }
        if moves.is_empty() {
            return;
        }
        self.change(p, |shapes, _, _| {
            for (members, dx, dy) in moves {
                for i in members {
                    if let Some(s) = shapes.get_mut(i) {
                        shapes::translate_shape(s, dx, dy);
                    }
                }
            }
        });
    }

    /// ein Feld aller ausgewählten Formen setzen (Bahn-Art, Frästiefe)
    pub fn set_field(&mut self, p: &mut Project, key: &str, v: Value) {
        self.change(p, |shapes, sel, _| {
            for &i in sel.iter() {
                if let Some(o) = shapes.get_mut(i).and_then(|s| s.as_object_mut()) {
                    o.insert(key.to_string(), v.clone());
                }
            }
        });
    }

    /// neue Formen ans Bett, danach ausgewählt
    pub fn add(&mut self, p: &mut Project, new: Vec<Value>) {
        if new.is_empty() {
            return;
        }
        self.change(p, |shapes, sel, _| {
            let start = shapes.len();
            shapes.extend(new);
            *sel = (start..shapes.len()).collect();
        });
    }

    /// Formen aus einer anderen Datei (insertproj.rs) einfügen und um `d` verschieben, mit den neuen Variablen. Ein Schritt
    pub fn insert_set(&mut self, p: &mut Project, new: Vec<Value>, d: [f64; 2], vars: Option<&[livevars::Var]>, layers: Option<&[drawlayers::Layer]>) {
        if new.is_empty() {
            return;
        }
        let before = p.shapes().to_vec();
        let was = p.data.get(livevars::VARS).cloned();
        if let Some(v) = vars {
            livevars::store(&mut p.data, v);
        }
        let lay = p.data.get(drawlayers::KEY).cloned();
        if let Some(l) = layers {
            // bisher ohne Ebenen: die vorhandenen Formen aller Betten bekommen ihre dazu – ein eigener Schritt davor
            self.set_layers(p, l);
        }
        let before = if lay.is_none() && layers.is_some() { p.shapes().to_vec() } else { before };
        let n = before.len();
        p.shapes_mut().extend(new);
        self.sel = (n..p.shapes().len()).collect();
        if d != [0.0; 2] {
            // erst an der alten Stelle, dann verschieben: Muster und verknüpfte Kopien wandern als Ganzes mit
            let there = p.shapes().to_vec();
            crate::insertproj::shift(&mut p.shapes_mut()[n..], d);
            self.notes.extend(crate::linked::sync_after(p, &there));
            self.sync_patterns(p, p.active, &there);
        }
        self.record(p, before);
        let now = p.data.get(livevars::VARS).cloned();
        if was != now {
            self.steps[self.pos - 1].data.push((livevars::VARS, was, now));
        }
    }

    /// Formen `remove` (Stellen im aktiven Bett) durch `new` ersetzen, als ein Schritt; die neuen sind danach ausgewählt
    /// (Text bearbeiten: alte Gruppe weg, neue hinten dran wie in der App)
    pub fn replace(&mut self, p: &mut Project, remove: &BTreeSet<usize>, new: Vec<Value>) {
        if remove.is_empty() && new.is_empty() {
            return;
        }
        self.change(p, |shapes, sel, _| {
            for &i in remove.iter().rev() {
                if i < shapes.len() {
                    shapes.remove(i);
                }
            }
            let start = shapes.len();
            shapes.extend(new);
            *sel = (start..shapes.len()).collect();
        });
    }
}

/// weder zu sehen noch zu ändern: verdeckte Seite, ausgeblendete oder gesperrte Ebene
fn untouchable(s: &Value) -> bool {
    not_shown(s) || crate::laserview::frozen(s)
}

/// Feld der Datei (Variablen, Hilfslinien) setzen; None = kein Feld
fn put_data(p: &mut Project, key: &str, v: &Option<Value>) {
    match v {
        Some(v) => drop(p.data.insert(key.into(), v.clone())),
        None => drop(p.data.shift_remove(key)),
    }
}

/// Teile der Auswahl: jede Gruppe ein Teil, sonst jede Form
fn units(p: &Project, sel: &BTreeSet<usize>) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut by_group: Vec<(String, usize)> = Vec::new();
    for &i in sel {
        let g = p.shapes().get(i).and_then(|s| s.get("groupId")).and_then(|g| g.as_str()).filter(|g| !g.is_empty());
        match g {
            Some(g) => match by_group.iter().find(|(k, _)| k == g) {
                Some((_, u)) => out[*u].push(i),
                None => {
                    by_group.push((g.to_string(), out.len()));
                    out.push(vec![i]);
                }
            },
            None => out.push(vec![i]),
        }
    }
    out
}

/// berührt eine Form das Rechteck? (ein Punkt drin oder eine Kante schneidet den Rand)
fn touches(s: &Value, r: &Bounds) -> bool {
    let inside = |q: &Pt| q.x >= r.min_x && q.x <= r.max_x && q.y >= r.min_y && q.y <= r.max_y;
    let edges = [
        (Pt { x: r.min_x, y: r.min_y }, Pt { x: r.max_x, y: r.min_y }),
        (Pt { x: r.max_x, y: r.min_y }, Pt { x: r.max_x, y: r.max_y }),
        (Pt { x: r.max_x, y: r.max_y }, Pt { x: r.min_x, y: r.max_y }),
        (Pt { x: r.min_x, y: r.max_y }, Pt { x: r.min_x, y: r.min_y }),
    ];
    let paths = shapes::shape_to_paths(s);
    if paths.is_empty() {
        return true; // Bild, Text: Rahmen genügt
    }
    for path in paths {
        let n = path.pts.len();
        if path.pts.iter().any(inside) {
            return true;
        }
        let last = if path.closed { n } else { n.saturating_sub(1) };
        for i in 0..last {
            let (a, b) = (path.pts[i], path.pts[(i + 1) % n]);
            if edges.iter().any(|(c, d)| crosses(a, b, *c, *d)) {
                return true;
            }
        }
    }
    false
}

fn crosses(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let o = |p: Pt, q: Pt, r: Pt| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2, d3, d4) = (o(c, d, a), o(c, d, b), o(a, b, c), o(a, b, d));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

/// Kennung wie newId() der App: Math.random().toString(36).substring(2, 11)
pub fn new_id(seed: &mut u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    (0..9)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            DIGITS[(*seed % 36) as usize] as char
        })
        .collect()
}

/// Kopien wie bei „Duplizieren“ (eigene Gruppen, Generator-Läufe und Bezüge), um dx/dy versetzt
fn copies_of(list: &[Value], seed: &mut u64, dx: f64, dy: f64) -> Vec<Value> {
    let mut out = crate::editcmd::make_copies(list, seed);
    out.iter_mut().for_each(|c| shapes::translate_shape(c, dx, dy));
    out
}

// ------------------------------------------------------------------ neue Formen (wie createPolyline/createCircle der App)

fn pts_json(pts: &[Pt]) -> Value {
    Value::Array(pts.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect())
}

pub fn polyline(seed: &mut u64, pts: &[Pt], closed: bool, mode: &str) -> Value {
    let mut s = json!({
        "id": new_id(seed), "type": "polyline", "points": pts_json(pts), "closed": closed,
        "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": mode, "millingDepth": -2.0
    });
    shapes::update_polyline_bounds(&mut s);
    s
}

pub fn circle(seed: &mut u64, cx: f64, cy: f64, r: f64) -> Value {
    json!({ "id": new_id(seed), "type": "circle", "x": cx, "y": cy, "w": r, "h": r, "rotation": 0, "millingMode": "outside", "millingDepth": -2.0 })
}

/// Stelle zwischen min und max: 0 = min, 0,5 = Mitte, 1 = max
pub fn along(min: f64, max: f64, at: f64) -> f64 {
    if at == 0.5 {
        (min + max) / 2.0
    } else if at == 1.0 {
        max
    } else {
        min + (max - min) * at
    }
}

/// Linie aus den geklickten Punkten (offen = Mitte der Linie fräsen, geschlossen = außen)
pub fn line_shape(seed: &mut u64, pts: &[[f64; 2]], closed: bool) -> Option<Value> {
    if pts.len() < 2 || (closed && pts.len() < 3) {
        return None;
    }
    let p: Vec<Pt> = pts.iter().map(|q| Pt { x: q[0], y: q[1] }).collect();
    Some(polyline(seed, &p, closed, if closed { "outside" } else { "on-line" }))
}

/// Form unter dem Mauszeiger (hit_test in src-ui/selst.rs: die zuletzt gezeichnete gewinnt)
pub fn hit(p: &Project, x: f64, y: f64, tol: f64) -> Option<usize> {
    let mut best = None;
    let mut best_d = tol;
    for i in crate::facts::near(p, x, y, tol) {
        let s = &p.shapes()[i];
        if untouchable(s) {
            continue;
        }
        let d = shapes::distance_to_shape(x, y, s);
        if d <= best_d {
            best_d = d;
            best = Some(i);
        }
    }
    best
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn proj() -> Project {
        Project::parse(
            r#"{"format":"cnc-craft-project","version":1,"bed":{"w":300,"h":200},"shapes":[
            {"id":"a","type":"circle","x":100,"y":100,"w":20,"h":20,"millingMode":"outside"},
            {"id":"b","type":"circle","x":300,"y":100,"w":10,"h":10,"millingMode":"inside","groupId":"g1"},
            {"id":"c","type":"circle","x":340,"y":100,"w":10,"h":10,"millingMode":"inside","groupId":"g1"},
            {"id":"d","type":"circle","x":500,"y":300,"w":10,"h":10,"side":"back"}]}"#,
        )
        .ok()
        .unwrap()
    }

    #[test]
    fn click_picks_the_outline_and_whole_groups() {
        let p = proj();
        assert_eq!(hit(&p, 120.0, 100.0, 3.0), Some(0));
        assert_eq!(hit(&p, 100.0, 100.0, 3.0), None, "Mitte eines Kreises ist nicht die Linie");
        assert_eq!(hit(&p, 510.0, 300.0, 3.0), None, "Rückseite nicht wählbar");
        let mut e = Editor::new(7);
        e.click(&p, Some(1), false, false);
        assert_eq!(e.sel, [1, 2].into());
        e.click(&p, Some(1), false, true);
        assert_eq!(e.sel, [1, 2].into(), "Klick auf schon Ausgewähltes lässt die Auswahl (zum Ziehen)");
        e.click(&p, None, false, false);
        e.click(&p, Some(1), false, true);
        assert_eq!(e.sel, [1].into());
        e.click(&p, Some(0), true, false);
        assert_eq!(e.sel, [0, 1].into());
        e.click(&p, Some(0), true, false);
        assert_eq!(e.sel, [1].into());
    }

    /// Rechteck als geschlossener Linienzug (wie aus der App gespeichert) mit einem Kreis darin: Klick auf den Rand
    /// trifft das Rechteck, Klick auf den Kreis den Kreis, Klick ins Leere dazwischen nichts
    #[test]
    fn click_on_a_polyline_edge() {
        let p = Project::parse(
            r#"{"format":"cnc-craft-project","version":1,"bed":{"w":300,"h":200},"shapes":[
            {"id":"r","type":"polyline","closed":true,"x":60,"y":60,"w":200,"h":120,
             "points":[{"x":60,"y":60},{"x":260,"y":60},{"x":260,"y":180},{"x":60,"y":180}]},
            {"id":"c","type":"circle","x":160,"y":120,"w":30,"h":30}]}"#,
        )
        .ok()
        .unwrap();
        assert_eq!(hit(&p, 61.5, 120.0, 3.0), Some(0), "linker Rand");
        assert_eq!(hit(&p, 150.0, 58.0, 3.0), Some(0), "oberer Rand, knapp außen");
        assert_eq!(hit(&p, 189.0, 120.0, 3.0), Some(1), "Kreis (x/y = Mitte, w = Halbmesser)");
        assert_eq!(hit(&p, 100.0, 120.0, 3.0), None, "Fläche zwischen beiden");
    }

    #[test]
    fn band_inside_and_touching() {
        let p = proj();
        let mut e = Editor::new(7);
        // links → rechts: nur was ganz drin liegt (Kreis a: 80..120)
        e.band(&p, [70.0, 70.0], [125.0, 130.0], false);
        assert_eq!(e.sel, [0].into());
        e.band(&p, [70.0, 70.0], [115.0, 130.0], false);
        assert!(e.sel.is_empty());
        // rechts → links: berührt genügt, Gruppe kommt ganz mit
        e.band(&p, [315.0, 95.0], [305.0, 105.0], false);
        assert_eq!(e.sel, [1, 2].into());
    }

    #[test]
    fn delete_undo_redo_and_history_kinds() {
        let mut p = proj();
        let mut e = Editor::new(7);
        e.sel = [0].into();
        e.delete(&mut p);
        assert_eq!(p.shapes().len(), 3);
        assert_eq!((e.steps()[0].kind, e.steps()[0].n), (Kind::Del, 1));
        assert!(e.undo(&mut p));
        assert_eq!(p.shapes()[0]["id"], "a");
        assert!(e.redo(&mut p));
        assert_eq!(p.shapes()[0]["id"], "b");
        e.jump(&mut p, 0);
        assert_eq!(p.shapes().len(), 4);
        // nach Rückgängig eine neue Änderung: die zurückgenommenen Schritte fallen weg
        e.sel = [0].into();
        e.set_pos(&mut p, [0.5, 0.5], Some(10.0), None);
        assert_eq!(e.steps().len(), 1);
        assert_eq!(e.steps()[0].kind, Kind::Move);
        assert_eq!(p.shapes()[0]["x"], 20.0);
        e.set_field(&mut p, "millingMode", "pocket".into());
        assert_eq!(e.steps()[1].kind, Kind::Props);
    }

    /// too much memory: the oldest steps fall away, ten always stay, and undo still leads to the right drawing
    #[test]
    fn oldest_steps_fall_away() {
        let mut p = proj();
        let mut e = Editor::new(7);
        e.sel = [0].into();
        for i in 0..30 {
            e.set_pos(&mut p, [0.5, 0.5], Some(100.0 + i as f64), None);
        }
        assert_eq!((e.steps().len(), e.pos), (30, 30));
        e.thin(usize::MAX);
        assert_eq!(e.steps().len(), 30, "enough room: nothing is lost");
        e.thin(0);
        assert_eq!((e.steps().len(), e.pos), (10, 10));
        for i in (0..10).rev() {
            assert!(e.undo(&mut p));
            // step k moved to 100 + k mm = 200 + 2k world pixels; before the first kept one comes step 19
            assert_eq!(p.shapes()[0]["x"], 200.0 + 2.0 * (19 + i) as f64);
        }
        assert!(!e.undo(&mut p), "further back is gone");
        assert!(e.redo(&mut p));
        assert_eq!(p.shapes()[0]["x"], 240.0);
    }

    #[test]
    fn paste_makes_new_ids_and_new_groups() {
        let mut p = proj();
        let mut e = Editor::new(7);
        e.sel = [1, 2].into();
        assert_eq!(e.copy(&p), 2);
        assert_eq!(e.paste(&mut p), 2);
        let s = p.shapes();
        assert_eq!(s.len(), 6);
        assert_ne!(s[4]["id"], "b");
        assert_eq!(s[4]["groupId"], s[5]["groupId"]);
        assert_ne!(s[4]["groupId"], "g1");
        assert_eq!(s[4]["x"], 310.0);
        assert_eq!(s[4]["y"], 90.0);
        assert_eq!(e.sel, [4, 5].into());
        assert_eq!(new_id(&mut 5).len(), 9);
    }

    /// Einfügen macht dasselbe wie Duplizieren: eigener Generator-Lauf, keine Merker, die zum Original gehören
    #[test]
    fn paste_belongs_to_nobody_else() {
        let mut p = proj();
        let gen = serde_json::json!({ "id": "run1", "t": "box" });
        p.shapes_mut()[0]["gen"] = gen.clone();
        p.shapes_mut()[0]["ngOut"] = "node".into();
        p.shapes_mut()[0]["from3d"] = "body".into();
        let mut e = Editor::new(7);
        e.sel = [0].into();
        e.copy(&p);
        e.paste(&mut p);
        let c = p.shapes().last().unwrap();
        assert!(c["gen"]["t"] == "box" && c["gen"]["id"] != "run1");
        assert!(c.get("ngOut").is_none() && c.get("from3d").is_none());
        assert_eq!(p.shapes()[0]["gen"], gen);
    }

    #[test]
    fn align_one_part_to_the_bed_and_mirror_keeps_the_box() {
        let mut p = proj();
        let mut e = Editor::new(7);
        e.sel = [1, 2].into();
        e.align(&mut p, "alignLeft");
        // eine Gruppe = ein Teil → an den Bettrand (Kreis b: 290 → 0)
        assert_eq!(p.shapes()[1]["x"], 10.0);
        assert_eq!(p.shapes()[2]["x"], 50.0);
        let before = e.bounds(&p).unwrap();
        e.transform(&mut p, "mirrorH");
        let after = e.bounds(&p).unwrap();
        assert!((before.min_x - after.min_x).abs() < 1e-9 && (before.max_x - after.max_x).abs() < 1e-9);
        assert_eq!(p.shapes()[1]["x"], 50.0);
        e.set_size(&mut p, [0.0, 0.0], Some(40.0), None, true);
        let b = e.bounds(&p).unwrap();
        assert!(((b.max_x - b.min_x) - 80.0).abs() < 1e-9);
    }

    #[test]
    fn new_shapes_like_the_app() {
        use crate::drawtools::{finish_drag, Made, Opts};
        let o = Opts::default();
        let one = |m: Made| match m {
            Made::Shapes(mut v) if v.len() == 1 => Some(v.remove(0)),
            _ => None,
        };
        let mut seed = 3;
        let r = one(finish_drag(&mut seed, Tool::Rect, &o, [0.0, 0.0], [20.0, -10.0], false, false)).unwrap();
        assert_eq!((r["type"].as_str(), r["closed"].as_bool(), r["millingMode"].as_str()), (Some("polyline"), Some(true), Some("outside")));
        assert_eq!((r["x"].as_f64(), r["y"].as_f64(), r["w"].as_f64(), r["h"].as_f64()), (Some(0.0), Some(-10.0), Some(20.0), Some(10.0)));
        let sq = one(finish_drag(&mut seed, Tool::Rect, &o, [0.0, 0.0], [20.0, 5.0], true, false)).unwrap();
        assert_eq!(sq["h"].as_f64(), Some(20.0));
        let c = one(finish_drag(&mut seed, Tool::Circle, &o, [10.0, 10.0], [13.0, 14.0], false, false)).unwrap();
        assert_eq!((c["type"].as_str(), c["w"].as_f64()), (Some("circle"), Some(5.0)));
        let el = one(finish_drag(&mut seed, Tool::Ellipse, &o, [0.0, 0.0], [10.0, 5.0], false, true)).unwrap();
        // Ellipse = Vieleck aus der App (make_ellipse_points): Maße bis auf die Sehnenhöhe
        assert_eq!(el["type"], "polyline");
        assert!((el["w"].as_f64().unwrap() - 10.0).abs() < 0.05 && (el["h"].as_f64().unwrap() - 5.0).abs() < 0.05, "{el}");
        assert!(one(finish_drag(&mut seed, Tool::Rect, &o, [0.0, 0.0], [0.0, 5.0], false, false)).is_none());
        let l = line_shape(&mut seed, &[[0.0, 0.0], [10.0, 0.0]], false).unwrap();
        assert_eq!((l["closed"].as_bool(), l["millingMode"].as_str()), (Some(false), Some("on-line")));
        assert!(line_shape(&mut seed, &[[0.0, 0.0], [10.0, 0.0]], true).is_none());
    }

    #[test]
    fn a_deleted_bed_comes_back_with_its_steps() {
        let mut p = Project::empty();
        let mut e = Editor::new(3);
        let add = |e: &mut Editor, p: &mut Project, bed: usize, x: f64| {
            p.set_active(bed);
            let c = circle(&mut e.seed, x, 0.0, 2.0);
            e.add(p, vec![c]);
        };
        p.add_bed();
        p.add_bed();
        for (b, x) in [(0, 1.0), (1, 2.0), (2, 3.0), (1, 4.0), (2, 5.0)] {
            add(&mut e, &mut p, b, x);
        }
        assert_eq!(e.beds_on_way(0), [0, 1, 2, 1, 2]);
        p.set_active(1);
        e.select_all(&p);
        drop_bed(&mut p, &mut e, 1);
        // ein Schritt mehr; die Schritte auf dem gelöschten Bett gibt es heute nicht, Bett 3 ist jetzt Bett 2
        let last = e.steps().last().unwrap();
        assert_eq!((e.pos, last.kind, last.n, e.sel.len()), (6, Kind::Del, 2, 0));
        assert_eq!((counts(&p), e.beds_on_way(0)), (vec![1, 2], vec![0, 1, 1, 1]));
        assert_eq!(e.beds_back(0).map(|b| b.0).collect::<Vec<_>>(), [1]);
        // zurück: das Bett ist wieder da und zu sehen
        e.undo(&mut p);
        assert_eq!((counts(&p), p.active), (vec![1, 2, 2], 1));
        e.jump(&mut p, 2);
        assert_eq!(counts(&p), [1, 1, 0]);
        e.jump(&mut p, 6);
        assert_eq!((counts(&p), p.active), (vec![1, 2], 1));
        // ein leeres Bett: auch ein Schritt
        let i = p.add_bed();
        p.set_active(i);
        drop_bed(&mut p, &mut e, i);
        let last = e.steps().last().unwrap();
        assert_eq!((e.pos, last.kind, last.n), (7, Kind::Del, 0));
        e.undo(&mut p);
        assert_eq!((counts(&p), p.active), (vec![1, 2, 0], 2));
    }

    /// Bett löschen wie der Papierkorb (bedtools.rs)
    pub(crate) fn drop_bed(p: &mut Project, e: &mut Editor, i: usize) {
        let was = Sheets::of(p);
        p.remove_bed(i);
        e.record_sheets(p, was, &[i]);
    }

    /// Kopien auf einem anderen Bett: Original samt Bett weg und wieder da, die Verknüpfung hält
    #[test]
    fn links_survive_a_deleted_bed() {
        let (mut p, mut e) = (Project::empty(), Editor::new(5));
        p.beds[0] = vec![json!({ "id": "a", "type": "circle", "x": 0, "y": 0, "w": 20, "h": 20, "rotation": 0 })];
        let k = p.add_bed();
        p.beds[k] = vec![json!({ "id": "b", "type": "circle", "x": 50, "y": 0, "w": 20, "h": 20, "rotation": 0, "link": { "of": "a" } })];
        // das Programm trägt Lage und Stempel des Originals nach
        p.set_active(k);
        assert!(crate::linked::refresh_shown(&mut p) && p.beds[k][0]["link"].get("h").is_some());
        let before = p.beds.clone();
        drop_bed(&mut p, &mut e, 0);
        for _ in 0..2 {
            e.undo(&mut p);
            assert_eq!(p.beds, before);
            // ohne Original ist die Kopie so lange eine normale Form
            e.redo(&mut p);
            assert_eq!((counts(&p), &p.beds[0][0]["x"], p.beds[0][0].get("link")), (vec![1], &before[1][0]["x"], None));
        }
    }

    #[test]
    fn one_step_across_beds() {
        let mut p = Project::empty();
        let mut e = Editor::new(5);
        p.beds[0] = vec![serde_json::json!({"id": "a", "type": "circle"})];
        let k = p.add_bed();
        p.beds[k] = vec![serde_json::json!({"id": "b", "type": "circle"})];
        let before = p.beds.clone();
        p.beds[0].push(serde_json::json!({"id": "c", "type": "circle"}));
        p.beds[1].clear();
        let n = p.add_bed();
        p.beds[n] = vec![serde_json::json!({"id": "d", "type": "circle"})];
        e.record_beds(&mut p, before.clone());
        assert_eq!(e.steps().len(), 1);
        let after = p.beds.clone();
        assert!(e.undo(&mut p));
        // das neue Bett ist wieder weg
        assert_eq!(p.beds, before);
        assert!(e.stuck.is_empty());
        assert!(e.redo(&mut p));
        assert_eq!(p.beds, after);
        // auf Bett 2 seitdem geändert: bleibt, wird gemeldet
        p.beds[1].push(serde_json::json!({"id": "x", "type": "circle"}));
        assert!(e.undo(&mut p));
        assert_eq!(p.beds[0], before[0]);
        assert_eq!(p.beds[1].len(), 1);
        assert_eq!(e.stuck, vec![1]);
        // nichts geändert: kein Schritt
        let mut e2 = Editor::new(5);
        let same = p.beds.clone();
        e2.record_beds(&mut p, same);
        assert!(!e2.can_undo());
    }

    /// ein Kreis auf Bett 1 und eine Verteilung auf zwei neue Betten
    fn spread_out() -> (Project, Editor) {
        let (mut p, mut e) = (Project::empty(), Editor::new(5));
        for x in 1..4 {
            let c = circle(&mut e.seed, 10.0 * x as f64, 0.0, 2.0);
            e.add(&mut p, vec![c]);
        }
        let before = p.beds.clone();
        for k in 1..3 {
            p.add_bed();
            p.move_to_bed(&[1], k);
        }
        p.set_bed_field(2, "mode", Some("plasma".into()));
        e.record_moved(&p, before);
        (p, e)
    }
    fn counts(p: &Project) -> Vec<usize> {
        p.beds.iter().map(Vec::len).collect()
    }

    #[test]
    fn new_beds_come_and_go_with_their_step() {
        let (mut p, mut e) = spread_out();
        let after = p.beds.clone();
        assert_eq!((counts(&p), e.pos, e.beds_going(3), e.beds_going(4)), (vec![1, 1, 1], 4, Some(1), None));
        // ein Name, den es danach bekam, kommt mit zurück
        p.set_bed_field(2, "name", Some("Rest".into()));
        assert!(e.undo(&mut p));
        assert_eq!((counts(&p), p.active, p.infos().len()), (vec![3], 0, 1));
        assert_eq!(e.beds_back(4).map(|(i, b)| (i, b["mode"].as_str().unwrap().to_string())).collect::<Vec<_>>(), [(1, "mill".into()), (2, "plasma".into())]);
        // davor geht es weiter, und alles wieder nach vorn
        e.jump(&mut p, 1);
        assert_eq!(counts(&p), [1]);
        e.jump(&mut p, 4);
        assert_eq!((&p.beds, p.bed_name(2).as_str(), p.machine_mode(2), p.machine_mode(1)), (&after, "Rest", "plasma", "mill"));
        assert!(e.beds_back(4).next().is_none() && e.stuck.is_empty());
    }

    #[test]
    fn beds_somebody_needs_stay() {
        // danach von Hand ein Bett angelegt: keins rückt nach
        let (mut p, mut e) = spread_out();
        p.add_bed();
        p.set_bed_field(3, "name", Some("mein".into()));
        e.undo(&mut p);
        assert_eq!((counts(&p), p.bed_name(3).as_str()), (vec![3, 0, 0, 0], "mein"));
        e.redo(&mut p);
        assert_eq!(counts(&p), [1, 1, 1, 0]);
        // Platte auf Bett 2 schon benutzt: nur Bett 3 verschwindet
        let (mut p, mut e) = spread_out();
        e.keep = 2;
        e.undo(&mut p);
        assert_eq!(counts(&p), [3, 0]);
        e.redo(&mut p);
        assert_eq!((counts(&p), p.machine_mode(2)), (vec![1, 1, 1], "plasma"));
        // ohne Schritt dorthin gelegt: bleibt liegen und wird gemeldet
        let (mut p, mut e) = spread_out();
        p.beds[2].push(serde_json::json!({"id": "x", "type": "circle"}));
        e.undo(&mut p);
        assert_eq!((counts(&p), &e.stuck), (vec![3, 0, 2], &vec![2]));
    }

    #[test]
    fn a_removed_bed_never_lets_a_step_hit_another_one() {
        // eins der neuen Betten gelöscht: erst kommt es zurück, dann verschwinden beide
        let (mut p, mut e) = spread_out();
        drop_bed(&mut p, &mut e, 1);
        assert_eq!((counts(&p), p.machine_mode(1)), (vec![1, 1], "plasma"));
        e.undo(&mut p);
        assert_eq!(counts(&p), [1, 1, 1]);
        e.undo(&mut p);
        assert_eq!(counts(&p), [3]);
        let end = e.steps().len();
        e.jump(&mut p, end);
        assert_eq!((counts(&p), p.machine_mode(1)), (vec![1, 1], "plasma"));
        // zurückgenommen, ein anderes Bett dazu und wieder weg: das ist ein neuer Schritt, davor geht alles
        let (mut p, mut e) = spread_out();
        e.undo(&mut p);
        let i = p.add_bed();
        drop_bed(&mut p, &mut e, i);
        assert!(!e.can_redo() && e.undo(&mut p) && e.undo(&mut p));
        assert_eq!(counts(&p), [2, 0]);
        // zurückgenommen und selbst ein Bett angelegt: Wiederholen benutzt es
        let (mut p, mut e) = spread_out();
        e.undo(&mut p);
        p.add_bed();
        e.redo(&mut p);
        assert_eq!(counts(&p), [1, 1, 1]);
    }

    /// Wie „Großes Teil teilen“: neue Betten hinten, einige alte weg, Aufteilung und Namen gesetzt. Ein Schritt
    fn resplit(p: &mut Project, e: &mut Editor, rnd: &mut dyn FnMut(usize) -> usize) {
        let (was, old, a) = (Sheets::of(p), p.beds.len(), p.active);
        for _ in 0..rnd(3) {
            let i = p.add_bed();
            p.beds[i] = vec![circle(&mut e.seed, rnd(500) as f64, 0.0, 3.0)];
            p.set_bed_field(i, "name", Some(format!("T{}", rnd(1000)).into()));
        }
        p.set_bed_field(a, "split", Some(json!({ "id": rnd(1000) })));
        let k = rnd(old);
        if k != a {
            p.beds[k] = vec![circle(&mut e.seed, rnd(500) as f64, 0.0, 4.0)];
            p.set_bed_field(k, "name", Some(format!("N{}", rnd(1000)).into()));
        }
        let gone: Vec<usize> = (0..old).filter(|&i| i != a && rnd(3) == 0).collect();
        gone.iter().rev().for_each(|&i| p.remove_bed(i));
        e.record_sheets(p, was, &gone);
    }

    #[test]
    fn beds_that_fell_away_come_back_to_their_place() {
        let (mut p, mut e) = (Project::empty(), Editor::new(3));
        for (i, name) in ["Teil", "A1", "B1", "C1", "Eigenes"].into_iter().enumerate() {
            if i > 0 {
                p.add_bed();
            }
            p.set_active(i);
            p.set_bed_field(i, "name", Some(name.into()));
            let c = circle(&mut e.seed, 10.0 * i as f64, 0.0, 2.0);
            e.add(&mut p, vec![c]);
        }
        let g = |bed: usize| guides::Guide { bed, vert: true, pos: bed as f64, fx: None };
        p.data.insert(guides::KEY.into(), guides::to_value(&[g(0), g(3), g(4)]).unwrap());
        p.set_active(0);
        let look = |p: &Project| (p.beds.to_vec(), p.bed_entries(), guides::of(p), p.active);
        let before = look(&p);
        // C1 und B1 weg, D1 dazu, A1 neu gefüllt
        let was = Sheets::of(&p);
        let i = p.add_bed();
        p.set_bed_field(i, "name", Some("D1".into()));
        p.beds[i] = p.beds[2].clone();
        p.beds[1].clear();
        p.set_bed_field(0, "split", Some(json!({ "id": "s" })));
        p.remove_bed(3);
        p.remove_bed(2);
        e.record_sheets(&p, was, &[2, 3]);
        let after = look(&p);
        let names = |p: &Project| (0..p.beds.len()).map(|i| p.bed_name(i)).collect::<Vec<_>>();
        assert_eq!((names(&p), after.2.clone()), (["Teil", "A1", "Eigenes", "D1"].map(String::from).to_vec(), vec![g(0), guides::Guide { bed: 2, ..g(4) }]));
        // die Schritte davor zeigen heute auf andere Nummern: Eigenes = 2, die beiden weg gibt es nicht
        assert_eq!(e.beds_on_way(0), [0, 1, 2, 0]);
        assert_eq!(e.beds_back(0).map(|(i, e)| (i, e["name"].as_str().unwrap().to_string())).collect::<Vec<_>>(), [(2, "B1".into()), (3, "C1".into())]);
        assert!(e.moves_beds(0) && e.moves_beds(5) && !e.moves_beds(6));
        for _ in 0..2 {
            e.undo(&mut p);
            assert_eq!(look(&p).0, before.0);
            assert_eq!(look(&p).1, before.1);
            assert_eq!((look(&p).2, look(&p).3), (before.2.clone(), before.3));
            e.redo(&mut p);
            assert_eq!(look(&p), after);
        }
        // ein Name, den das Bett danach bekam, bleibt
        p.set_bed_field(1, "name", Some("Meins".into()));
        e.undo(&mut p);
        assert_eq!(names(&p), ["Teil", "Meins", "B1", "C1", "Eigenes"]);
        e.jump(&mut p, 0);
        assert_eq!(counts(&p), [0; 5]);
        e.jump(&mut p, 6);
        // „Eigenes“ und dann das geteilte Bett selbst gelöscht: alles kommt der Reihe nach zurück
        drop_bed(&mut p, &mut e, 2);
        drop_bed(&mut p, &mut e, 0);
        assert_eq!((names(&p), e.steps().len()), (["Meins", "D1"].map(String::from).to_vec(), 8));
        e.undo(&mut p);
        assert_eq!((names(&p), sc_split(&p)), (["Teil", "Meins", "D1"].map(String::from).to_vec(), true));
        e.undo(&mut p);
        assert_eq!(names(&p), ["Teil", "Meins", "Eigenes", "D1"]);
        assert_eq!(guides::of(&p), after.2);
        e.undo(&mut p);
        assert_eq!((names(&p), counts(&p)), (["Teil", "Meins", "B1", "C1", "Eigenes"].map(String::from).to_vec(), vec![1; 5]));
        assert_eq!((guides::of(&p), sc_split(&p)), (before.2, false));
        e.jump(&mut p, 0);
        assert_eq!(counts(&p), [0; 5]);
        e.jump(&mut p, 8);
        assert_eq!((names(&p), counts(&p)), (["Meins", "D1"].map(String::from).to_vec(), vec![0, 1]));
    }
    fn sc_split(p: &Project) -> bool {
        p.bed_entry(0).is_some_and(|b| b.get("split").is_some())
    }

    /// Betten auch selbst löschen, alles durcheinander: kein Bett bekommt je die Formen eines anderen
    #[test]
    fn no_bed_ever_gets_the_shapes_of_another_one() {
        for case in 0..400u64 {
            let mut r = case * 104_729 + 7;
            let mut rnd = |n: usize| {
                r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (r >> 33) as usize % n
            };
            let (mut p, mut e) = (Project::empty(), Editor::new(case + 1));
            // jedes Bett bekommt eine Marke; dazu alles, was je darauf lag
            let mut ever: std::collections::HashMap<u64, Vec<Vec<Value>>> = Default::default();
            let mut next = 0u64;
            let mut note = |p: &mut Project, back: bool, turn: usize| {
                for i in 0..p.beds.len() {
                    match p.bed_entry(i).and_then(|b| b.get("mark")).and_then(Value::as_u64) {
                        Some(m) if back => assert!(ever[&m].contains(&p.beds[i]), "{case}/{turn}: Bett {i}"),
                        Some(m) => ever.get_mut(&m).unwrap().push(p.beds[i].clone()),
                        None => {
                            next += 1;
                            p.set_bed_field(i, "mark", Some(next.into()));
                            ever.insert(next, vec![Vec::new(), p.beds[i].clone()]);
                        }
                    }
                }
            };
            for turn in 0..40 {
                let at = e.pos;
                match rnd(9) {
                    0..=2 => {
                        let c = circle(&mut e.seed, rnd(500) as f64, 0.0, 2.0);
                        e.add(&mut p, vec![c]);
                    }
                    3 => resplit(&mut p, &mut e, &mut rnd),
                    4 => {
                        let i = rnd(p.beds.len());
                        p.set_active(i);
                    }
                    5 => drop(p.add_bed()),
                    6 if p.beds.len() > 1 => {
                        let i = rnd(p.beds.len());
                        drop_bed(&mut p, &mut e, i);
                    }
                    _ => {
                        let to = rnd(e.steps().len() + 1);
                        // einzeln: ein selbst angelegtes Bett kann beim Wiederholen Formen eines alten bekommen
                        while e.pos != to {
                            let was = e.pos;
                            e.jump(&mut p, if to < was { was - 1 } else { was + 1 });
                            assert_ne!(e.pos, was, "{case}/{turn}");
                            note(&mut p, e.pos < was, turn);
                        }
                        continue;
                    }
                }
                note(&mut p, e.pos < at, turn);
                assert!(e.pos <= e.steps().len() && p.active < p.beds.len() && p.infos().len() == p.beds.len() && p.bed_entries().len() == p.beds.len(), "{case}/{turn}");
            }
        }
    }

    /// Zufällig zeichnen, verteilen, teilen, Betten anlegen und löschen, vor und zurück: jeder Stand sieht immer gleich aus
    #[test]
    fn every_state_comes_back() {
        for case in 0..200u64 {
            let mut r = case * 7919 + 13;
            let mut rnd = |n: usize| {
                r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (r >> 33) as usize % n
            };
            let (mut p, mut e) = (Project::empty(), Editor::new(case + 1));
            // Inhalt aller Betten (ohne leere am Ende) je Stand des Verlaufs
            let look = |p: &Project| {
                let mut l: Vec<(Vec<Value>, String, Option<Value>)> = (0..p.beds.len()).map(|i| (p.beds[i].clone(), p.bed_name(i), p.bed_entry(i).and_then(|b| b.get("split")).cloned())).collect();
                while l.last().is_some_and(|b| b.0.is_empty() && b.1.is_empty() && b.2.is_none()) {
                    l.pop();
                }
                l
            };
            let mut seen = vec![look(&p)];
            for _ in 0..40 {
                let mut new = false;
                match rnd(9) {
                    8 if p.beds.len() > 1 => {
                        let i = if rnd(2) == 0 { p.active } else { rnd(p.beds.len()) };
                        drop_bed(&mut p, &mut e, i);
                        new = true;
                    }
                    7 => {
                        resplit(&mut p, &mut e, &mut rnd);
                        new = true;
                    }
                    0 | 1 => {
                        let c = circle(&mut e.seed, rnd(500) as f64, 0.0, 2.0);
                        e.add(&mut p, vec![c]);
                        new = true;
                    }
                    2 if p.shapes().len() > 1 => {
                        let before = p.beds.clone();
                        for _ in 0..1 + rnd(3) {
                            let k = if rnd(3) == 0 { rnd(p.beds.len()) } else { p.add_bed() };
                            p.move_to_bed(&[0], k);
                        }
                        // nur neue leere Betten sind kein Schritt
                        new = look(&p) != seen[e.pos];
                        if new {
                            e.record_moved(&p, before);
                        }
                    }
                    3 => {
                        let i = rnd(p.beds.len());
                        p.set_active(i);
                    }
                    4 => drop(p.add_bed()),
                    _ => {
                        let to = rnd(e.steps().len() + 1);
                        e.jump(&mut p, to);
                        assert_eq!(e.pos, to, "{case}");
                    }
                }
                if new {
                    seen.truncate(e.pos);
                    seen.push(look(&p));
                }
                assert_eq!(look(&p), seen[e.pos], "{case}: {}", e.pos);
                assert!(e.stuck.is_empty() && p.active < p.beds.len() && p.infos().len() == p.beds.len(), "{case}");
            }
        }
    }
}
