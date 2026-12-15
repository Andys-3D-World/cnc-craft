//! DATEI-DIALOGE – eine Stelle für alle. Der Dialog des Systems hält das Fenster an, solange er offen ist: es zeichnet nicht,
//! und Stopp ist nicht zu erreichen. Solange sich an der Maschine etwas bewegt (Job, Antasten, Fahren, Senden an den
//! Plotter), geht darum keiner auf; die Konsole sagt, warum. Sonst genau wie rfd::FileDialog.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// gesperrt: setzt App jedes Bild (motion_now)
static LOCKED: AtomicBool = AtomicBool::new(false);
/// ein Dialog wurde abgelehnt: App sagt es in der Konsole
static REFUSED: AtomicBool = AtomicBool::new(false);

pub fn set_locked(on: bool) {
    LOCKED.store(on, Ordering::SeqCst);
}
/// seit der letzten Frage ein Dialog abgelehnt?
pub fn take_refused() -> bool {
    REFUSED.swap(false, Ordering::SeqCst)
}
/// Darf jetzt ein Dialog aufgehen? (nein = merken für die Konsole)
fn may_open() -> bool {
    let ok = !LOCKED.load(Ordering::SeqCst);
    if !ok {
        REFUSED.store(true, Ordering::SeqCst);
    }
    ok
}

#[derive(Debug, Clone, Default)]
pub struct FileDialog(rfd::FileDialog);

impl FileDialog {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_title(self, t: impl Into<String>) -> Self {
        FileDialog(self.0.set_title(t))
    }
    pub fn add_filter(self, name: impl Into<String>, ext: &[impl ToString]) -> Self {
        FileDialog(self.0.add_filter(name, ext))
    }
    pub fn set_file_name(self, n: impl Into<String>) -> Self {
        FileDialog(self.0.set_file_name(n))
    }
    pub fn set_directory(self, d: impl AsRef<Path>) -> Self {
        FileDialog(self.0.set_directory(d))
    }
    pub fn pick_file(self) -> Option<PathBuf> {
        may_open().then(|| self.0.pick_file()).flatten()
    }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        may_open().then(|| self.0.pick_files()).flatten()
    }
    pub fn save_file(self) -> Option<PathBuf> {
        may_open().then(|| self.0.save_file()).flatten()
    }
    pub fn pick_folder(self) -> Option<PathBuf> {
        may_open().then(|| self.0.pick_folder()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_dialog_opens_while_something_moves() {
        // nur die gesperrte Seite: ein echter Dialog geht im Test nie auf
        set_locked(true);
        assert!(!take_refused());
        assert_eq!(FileDialog::new().set_title("x").add_filter("a", &["nc"]).pick_file(), None);
        assert!(take_refused() && !take_refused());
        assert_eq!(FileDialog::new().set_file_name("a.nc").save_file(), None);
        assert_eq!(FileDialog::new().pick_files(), None);
        assert_eq!(FileDialog::new().pick_folder(), None);
        assert!(take_refused());
    }

    /// Kein anderer Ruf an rfd: jeder Datei-Dialog geht durch diese Stelle
    #[test]
    fn every_file_dialog_goes_through_here() {
        fn walk(d: &Path, bad: &mut Vec<String>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, bad);
                } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("filedlg.rs") {
                    let t = std::fs::read_to_string(&p).unwrap();
                    if t.contains(concat!("rfd::", "FileDialog")) {
                        bad.push(p.display().to_string());
                    }
                }
            }
        }
        let mut bad = vec![];
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
    }
}
