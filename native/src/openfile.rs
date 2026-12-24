//! DOPPELKLICK AUF EINE .cncc-DATEI (Finder, Explorer, Dateimanager) – öffnet sie wie „Datei → Öffnen“, bei ungespeicherten
//! Änderungen also erst mit der Frage. Angemeldet wird die Endung im Paket (`fileAssociations` in tauri.conf.json, unter
//! Linux dazu linux/cnc-craft-mime.xml).
//!  - Mac: die Datei kommt nicht als Argument, sondern als Nachricht („odoc“), beim Start und auch ins laufende Programm.
//!    winit nimmt sie nicht an, deshalb meldet `hook` einen eigenen Empfänger an
//!  - Windows/Linux: das System startet das Programm noch einmal, mit der Datei als Argument. Läuft es schon, reicht das neue
//!    die Datei an das laufende weiter und endet (`hand_over`): zwei Fenster teilten sich sonst eine Sicherung
//! Geöffnet wird immer nur ein Projekt (es gibt ein Fenster); bei mehreren auf einmal das erste.
use crate::{import, App};
use eframe::egui::{self, UserAttentionType, ViewportCommand};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// was das System geschickt hat und noch nicht offen ist
static WAITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CTX: OnceLock<egui::Context> = OnceLock::new();

fn is_project(p: &Path) -> bool {
    p.file_name().is_some_and(|n| import::ext_of(&n.to_string_lossy()) == "cncc" || crate::lbrnopen::is_file(&n.to_string_lossy()))
}

/// von mehreren Projekten nur das erste
fn pick(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut project = false;
    files.into_iter().filter(|p| !is_project(p) || !std::mem::replace(&mut project, true)).collect()
}

fn push(files: Vec<PathBuf>) {
    let files = pick(files);
    if files.is_empty() {
        return;
    }
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).extend(files);
    if let Some(c) = CTX.get() {
        c.request_repaint();
    }
}

fn take() -> Option<PathBuf> {
    let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    if w.is_empty() { None } else { Some(w.remove(0)) }
}

/// Argument vom System: Linux reicht je nach Schreibtisch auch `file:///…` herein
pub fn from_arg(a: &std::ffi::OsStr) -> PathBuf {
    let Some(rest) = a.to_str().and_then(|s| s.strip_prefix("file://")) else { return a.into() };
    // vor dem Pfad darf ein Rechnername stehen (file://localhost/…)
    let rest = &rest[rest.find('/').unwrap_or(0)..];
    let (b, mut out, mut i) = (rest.as_bytes(), Vec::with_capacity(rest.len()), 0);
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_or_else(|_| a.into(), PathBuf::from)
}

impl App {
    /// Datei, mit der das Programm gestartet wurde (Argument oder am Mac die Nachricht, die vor dem ersten Bild kommt)
    pub(crate) fn file_at_start(ctx: &egui::Context, arg: Option<PathBuf>) -> Option<PathBuf> {
        let _ = CTX.set(ctx.clone());
        arg.or_else(take)
    }

    /// Dateien vom System öffnen. Läuft in `logic`, also auch bei verkleinertem Fenster
    pub(crate) fn files_poll(&mut self, ctx: &egui::Context) {
        if WAITING.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            return;
        }
        // steht schon eine Frage offen („Speichern?“, Wiederherstellung), kommt zuerst deren Antwort
        if !self.safe_ready() || self.safe_asking() || self.ins_ask.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        let Some(p) = take() else { return };
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        // falls das System das Fenster nicht nach vorn lässt: in der Leiste melden
        ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(UserAttentionType::Informational));
        ctx.request_repaint();
        if !is_project(&p) {
            if App::sim_is_gcode(&p) {
                self.sim_open_path(p);
                self.st.page = crate::shell::Page::Sim;
            } else {
                self.import_path(p);
            }
            return;
        }
        // dieselbe Datei noch einmal, mit offenen Änderungen: nur das Fenster zeigen
        if self.path.as_deref() == Some(&*p) && self.dirty_now() {
            return;
        }
        self.a2.start.open = false;
        self.open_path(p);
    }
}

// ------------------------------------------------------------------ an das laufende Programm weiterreichen

const LOCK: &str = "running.lock";
const EXT: &str = "open";
/// so lange wartet das zweite Programm, bis das laufende die Datei nimmt; sonst startet es selbst
const PATIENCE: Duration = Duration::from_secs(3);

/// Sperre des laufenden Programms; geht mit ihm auf, auch bei einem Absturz
fn claim(dir: &Path) -> Option<File> {
    std::fs::create_dir_all(dir).ok()?;
    let f = File::options().create(true).truncate(false).write(true).open(dir.join(LOCK)).ok()?;
    f.try_lock().ok().map(|_| f)
}

/// Zettel mit dem Pfad hinlegen; true = das laufende Programm hat ihn genommen
fn ask_running(dir: &Path, file: &Path, patience: Duration) -> bool {
    let Some(text) = std::path::absolute(file).ok().and_then(|p| p.to_str().map(str::to_string)) else { return false };
    let id = std::process::id();
    let (tmp, note) = (dir.join(format!("{id}.open-tmp")), dir.join(format!("{id}.{EXT}")));
    if std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &note)).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    let end = Instant::now() + patience;
    while note.exists() {
        if Instant::now() > end {
            // selbst wieder weggenommen: dann öffnet es hier. Schon weg: das laufende war doch noch schneller
            return std::fs::remove_file(&note).is_err();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Zettel einsammeln. Wer ihn löscht, öffnet die Datei – so nimmt sie nie beide
fn collect(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let notes = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == EXT));
    notes.filter_map(|n| std::fs::read_to_string(&n).ok().filter(|_| std::fs::remove_file(&n).is_ok())).map(PathBuf::from).filter(|p| p.is_absolute()).collect()
}

/// Windows/Linux beim Start: true = das schon laufende Programm öffnet die Datei, dieses hier kann gehen
pub fn hand_over(file: Option<&Path>) -> bool {
    // Bilder und Messungen (CNC_NATIVE_SHOT, …_BENCH) laufen für sich
    let alone = ["CNC_NATIVE_SHOT", "CNC_NATIVE_BENCH", "CNC_NATIVE_FRAMES"].iter().any(|k| std::env::var_os(k).is_some());
    if cfg!(target_os = "macos") || alone {
        return false;
    }
    let Some(dir) = crate::natstore::path().and_then(|p| p.parent().map(Path::to_path_buf)) else { return false };
    let mut held = claim(&dir);
    if held.is_none() && !crate::gpu::second_try() && file.is_some_and(|f| is_project(f) && ask_running(&dir, f, PATIENCE)) {
        return true;
    }
    if held.is_some() {
        // was von einem früheren Lauf liegen blieb, öffnet niemand mehr
        collect(&dir);
    }
    std::thread::spawn(move || loop {
        // nach einem Update läuft das alte Programm noch kurz: die Sperre übernehmen, sobald sie frei ist
        if held.is_none() {
            held = claim(&dir);
        }
        if held.is_some() {
            push(collect(&dir));
        }
        std::thread::sleep(Duration::from_millis(400));
    });
    false
}

// ------------------------------------------------------------------ Mac

#[cfg(not(target_os = "macos"))]
pub fn hook() {}

/// vor dem Start der Oberfläche aufrufen: Empfänger für „Dokumente öffnen“ anmelden, sobald das Programm hochfährt
#[cfg(target_os = "macos")]
pub fn hook() {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send, sel};
    let me = mac::Receiver::new();
    let name = objc2_foundation::NSString::from_str("NSApplicationWillFinishLaunchingNotification");
    // SAFETY: Hauptfaden, alle Nachrichten mit den Typen aus AppKit/Foundation; `me` lebt danach bis zum Programmende
    unsafe {
        let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
        let none: *const AnyObject = std::ptr::null();
        let _: () = msg_send![center, addObserver: &*me, selector: sel!(willFinish:), name: &*name, object: none];
    }
    std::mem::forget(me);
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{class, define_class, msg_send, sel, AllocAnyThread};
    use objc2_foundation::NSString;
    use std::path::PathBuf;

    const fn code(c: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*c)
    }

    define_class!(
        // SAFETY: NSObject stellt keine Bedingungen, eigene Daten gibt es nicht
        #[unsafe(super(NSObject))]
        #[name = "CncCraftOpenFiles"]
        pub struct Receiver;

        impl Receiver {
            /// jetzt hat AppKit seine eigenen Empfänger gesetzt, die Datei vom Start ist aber noch nicht zugestellt
            #[unsafe(method(willFinish:))]
            fn will_finish(&self, _note: *mut AnyObject) {
                // SAFETY: Klasse und Nachricht gibt es seit macOS 10.0; Klasse „aevt“, Ereignis „odoc“
                unsafe {
                    let m: *mut AnyObject = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
                    let _: () = msg_send![m, setEventHandler: self, andSelector: sel!(openDocs:withReply:), forEventClass: code(b"aevt"), andEventID: code(b"odoc")];
                }
            }
            #[unsafe(method(openDocs:withReply:))]
            fn open_docs(&self, event: *mut AnyObject, _reply: *mut AnyObject) {
                super::push(files(event));
            }
        }
    );

    impl Receiver {
        pub fn new() -> Retained<Self> {
            // SAFETY: init von NSObject
            unsafe { msg_send![Self::alloc(), init] }
        }
    }

    /// Dateien aus der Nachricht: eine Liste (gezählt ab 1) oder ein einzelner Eintrag
    fn files(event: *mut AnyObject) -> Vec<PathBuf> {
        let mut out = Vec::new();
        // SAFETY: `event` kommt von AppKit (NSAppleEventDescriptor); jedes Ergebnis darf nil sein und wird geprüft
        unsafe {
            let list: Option<Retained<AnyObject>> = msg_send![event, paramDescriptorForKeyword: code(b"----")];
            let Some(list) = list else { return out };
            let n: isize = msg_send![&list, numberOfItems];
            for i in 1..=n.max(1) {
                let one: Option<Retained<AnyObject>> = if n == 0 { Some(list.clone()) } else { msg_send![&list, descriptorAtIndex: i] };
                let url: Option<Retained<AnyObject>> = one.and_then(|d| msg_send![&d, coerceToDescriptorType: code(b"furl")]).and_then(|d: Retained<AnyObject>| msg_send![&d, fileURLValue]);
                let path: Option<Retained<NSString>> = url.and_then(|u| msg_send![&u, path]);
                out.extend(path.map(|p| PathBuf::from(p.to_string())));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-openfile-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn arguments_are_paths_or_file_urls() {
        assert_eq!(from_arg("/a/b c.cncc".as_ref()), Path::new("/a/b c.cncc"));
        assert_eq!(from_arg("file:///a/b%20c%C3%A4.cncc".as_ref()), Path::new("/a/b cä.cncc"));
        assert_eq!(from_arg("file://localhost/a.cncc".as_ref()), Path::new("/a.cncc"));
        assert_eq!(from_arg("file:///100%.cncc".as_ref()), Path::new("/100%.cncc"));
    }

    #[test]
    fn only_the_first_of_several_projects() {
        let l = |s: &[&str]| s.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(pick(l(&["a.cncc", "b.CNCC", "c.dxf", "d.cncc"])), l(&["a.cncc", "c.dxf"]));
    }

    #[test]
    fn the_running_program_takes_the_file() {
        let d = dir("take");
        let held = claim(&d).unwrap();
        // a second program does not get the lock while the first one runs
        assert!(claim(&d).is_none());
        let (d2, f) = (d.clone(), d.join("ä b.cncc"));
        let f2 = f.clone();
        let second = std::thread::spawn(move || ask_running(&d2, &f2, Duration::from_secs(20)));
        let end = Instant::now() + Duration::from_secs(20);
        let mut got = Vec::new();
        while got.is_empty() && Instant::now() < end {
            got = collect(&d);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(got, [f]);
        assert!(second.join().unwrap());
        drop(held);
        assert!(claim(&d).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nobody_answers_the_second_program_opens_it_itself() {
        let d = dir("alone");
        assert!(!ask_running(&d, &d.join("a.cncc"), Duration::from_millis(120)));
        // nothing is left behind that a later start would open
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The package registers the ending on every system, with the same type everywhere
    #[test]
    fn the_package_registers_the_ending() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let a = &v["bundle"]["fileAssociations"][0];
        assert_eq!(a["ext"][0], "cncc");
        let mime = a["mimeType"].as_str().unwrap();
        let xml = include_str!("../linux/cnc-craft-mime.xml");
        assert!(xml.contains(&format!("type=\"{mime}\"")) && xml.contains("pattern=\"*.cncc\""));
        for k in ["deb", "rpm"] {
            assert_eq!(v["bundle"]["linux"][k]["files"]["/usr/share/mime/packages/cnc-craft.xml"], "linux/cnc-craft-mime.xml");
        }
        for readme in [include_str!("../../README.md"), include_str!("../../README.de.md")] {
            assert!(readme.contains(&format!("MimeType={mime};")));
        }
    }
}
