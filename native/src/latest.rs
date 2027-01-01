//! RECHNUNG EINES FENSTERS IM HINTERGRUND – das Fenster bleibt bedienbar, auch wenn eine Rechnung lange braucht.
//! Immer nur ein Faden; was sich inzwischen an den Feldern geändert hat, kommt danach dran, Zwischenstände fallen weg.
//! Kleine Fälle sind fertig, bevor das Bild gezeichnet wird (`SHORT`), man sieht davon nichts.
use crate::edit::SelKey;
use eframe::egui;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// so lange wartet ein Bild höchstens auf die Antwort
const SHORT: Duration = Duration::from_millis(25);
/// ab dann steht „wird gerechnet …“ im Fenster (ein kurzes Aufblitzen wäre unruhig)
pub const SHOW: Duration = Duration::from_millis(200);

/// In Tests wartet jedes Bild auf die Antwort: sonst hinge das Ergebnis davon ab, wie schnell der Computer ist
#[cfg(test)]
pub static TEST_SHORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn patience() -> Duration {
    #[cfg(test)]
    if !TEST_SHORT.load(std::sync::atomic::Ordering::Relaxed) {
        return Duration::from_secs(600);
    }
    SHORT
}

/// `K` = Eingaben, `R` = Ergebnis dazu
pub struct Latest<K, R> {
    done: Option<(K, R)>,
    run: Option<(K, Instant, mpsc::Receiver<R>)>,
}
impl<K, R> Default for Latest<K, R> {
    fn default() -> Self {
        Latest { done: None, run: None }
    }
}

impl<K: Clone + PartialEq, R: Send + 'static> Latest<K, R> {
    /// Jedes Bild rufen. Fehlt das Ergebnis zu `k`, rechnet `job` in einem eigenen Faden. true = `value` passt zu `k`
    pub fn ask(&mut self, ctx: &egui::Context, k: &K, job: impl FnOnce() -> Box<dyn FnOnce() -> R + Send>) -> bool {
        self.fetch(Duration::ZERO);
        if self.at(k).is_some() {
            return true;
        }
        if self.run.is_none() {
            let (tx, rx) = mpsc::channel();
            let (job, ctx) = (job(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(job());
                ctx.request_repaint();
            });
            self.run = Some((k.clone(), Instant::now(), rx));
            self.fetch(patience());
        }
        let there = self.at(k).is_some();
        if !there {
            ctx.request_repaint_after(SHOW);
        }
        there
    }

    fn fetch(&mut self, wait: Duration) {
        let Some((k, _, rx)) = &self.run else { return };
        match rx.recv_timeout(wait) {
            Ok(r) => self.done = Some((k.clone(), r)),
            Err(mpsc::RecvTimeoutError::Timeout) => return,
            // der Faden ist ohne Antwort weg
            Err(mpsc::RecvTimeoutError::Disconnected) => {}
        }
        self.run = None;
    }

    /// Ergebnis genau zu diesen Eingaben
    pub fn at(&self, k: &K) -> Option<&R> {
        self.done.as_ref().filter(|d| d.0 == *k).map(|d| &d.1)
    }

    /// das letzte fertige Ergebnis, auch wenn die Felder schon weiter sind
    pub fn value(&self) -> Option<&R> {
        self.done.as_ref().map(|d| &d.1)
    }

    /// das letzte fertige Ergebnis herausnehmen, auch ein älteres
    pub fn take_last(&mut self) -> Option<R> {
        self.done.take().map(|d| d.1)
    }
    /// Ergebnis genau zu diesen Eingaben herausnehmen
    pub fn take(&mut self, k: &K) -> Option<R> {
        self.at(k)?;
        self.done.take().map(|d| d.1)
    }

    /// rechnet schon so lange, dass es im Fenster stehen soll
    pub fn slow(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.1.elapsed() >= SHOW)
    }

    /// beim nächsten Bild noch einmal rechnen
    pub fn again(&mut self) {
        self.done = None;
    }
}

type Memo = (SelKey, String, Rc<dyn Any>);
thread_local! {
    static MEMO: RefCell<HashMap<&'static str, Memo>> = RefCell::new(HashMap::new());
}
/// Was ein Fenster bei jedem Bild braucht (Zählungen, Hinweise), nur neu gerechnet, wenn sich die Zeichnung, die Auswahl
/// oder die Werte im Fenster geändert haben. `tag` = welche Rechnung; gemerkt wird je Rechnung nur die letzte
pub fn memo<T: 'static>(tag: &'static str, key: &SelKey, values: &impl std::fmt::Debug, f: impl FnOnce() -> T) -> Rc<T> {
    let values = format!("{values:?}");
    let old = MEMO.with_borrow(|m| m.get(tag).filter(|x| x.0 == *key && x.1 == values).map(|x| x.2.clone()));
    if let Some(r) = old.and_then(|r| r.downcast::<T>().ok()) {
        return r;
    }
    let r = Rc::new(f());
    MEMO.with_borrow_mut(|m| m.insert(tag, (key.clone(), values, r.clone())));
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memo_follows_drawing_selection_and_values() {
        let mut p = crate::project::Project::parse(r#"{"format":"cnc-craft-project","version":1,"bed":{"w":300,"h":200},"shapes":[{"id":"a"},{"id":"b"}]}"#).ok().unwrap();
        let mut ed = crate::edit::Editor::new(1);
        let runs = std::cell::Cell::new(0);
        let ask = |k: &SelKey, v: f64| *memo("test", k, &v, || runs.replace(runs.get() + 1));
        let k = ed.key(&p);
        assert_eq!([ask(&k, 1.0), ask(&k, 1.0), ask(&k, 2.0), ask(&k, 1.0)], [0, 0, 1, 2]);
        ed.sel.insert(1);
        assert_eq!([ask(&ed.key(&p), 1.0), ask(&ed.key(&p), 1.0)], [3, 3]);
        p.shapes_mut()[0]["x"] = 5.into();
        assert_eq!(ask(&ed.key(&p), 1.0), 4);
    }

    #[test]
    fn newest_input_wins_and_runs_once() {
        let ctx = egui::Context::default();
        let mut l: Latest<u32, u32> = Latest::default();
        let (go, gate) = mpsc::channel::<()>();
        // wartet auf das Zeichen: das Bild geht trotzdem weiter (hier mit kurzer Geduld nachgestellt)
        l.run = {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = gate.recv();
                let _ = tx.send(10);
            });
            Some((1, Instant::now() - SHOW, rx))
        };
        for k in [2, 3] {
            assert!(!l.ask(&ctx, &k, || panic!("one at a time")));
            assert!(l.value().is_none() && l.slow());
        }
        let _ = go.send(());
        while l.run.is_some() {
            l.fetch(Duration::from_millis(5));
        }
        assert_eq!(l.value(), Some(&10));
        // jetzt das neueste, danach nichts mehr
        assert!(l.ask(&ctx, &3, || Box::new(|| 30)));
        assert_eq!(l.value(), Some(&30));
        assert!(l.ask(&ctx, &3, || panic!("already there")));
        l.again();
        assert!(l.ask(&ctx, &3, || Box::new(|| 31)) && l.value() == Some(&31));
    }

    #[test]
    fn a_lost_thread_is_not_waited_for() {
        let ctx = egui::Context::default();
        let mut l: Latest<u32, u32> = Latest::default();
        let (tx, rx) = mpsc::channel();
        drop(tx);
        l.run = Some((1, Instant::now(), rx));
        assert!(l.ask(&ctx, &1, || Box::new(|| 5)) && l.value() == Some(&5) && !l.slow());
    }
}
