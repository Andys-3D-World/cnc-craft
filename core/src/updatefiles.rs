//! KOPIE DER BISHERIGEN APPIMAGE beim Update (ohne Tauri: auch das native Programm nutzt diese Datei).
use std::path::{Path, PathBuf};

/// Name der Kopie: Präfix + alte Version + Endung. Nur eigene Dateien mit diesem Muster werden je entfernt.
pub const COPY_PREFIX: &str = "CNC.Craft_";
pub const COPY_SUFFIX: &str = "_previous.AppImage";

/// Name der Kopie für Version `version` (nur Buchstaben, Ziffern, Punkt und Minus – kein Pfad möglich)
pub fn copy_name(version: &str) -> String {
    let v: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .collect();
    format!("{COPY_PREFIX}{v}{COPY_SUFFIX}")
}

/// Gleiche Datei? (über den echten Pfad; lässt sich einer nicht auflösen, gilt „gleich“ – dann wird nichts angefasst)
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b || a.file_name() == b.file_name(),
    }
}

/// Legt eine Kopie von `current` (die laufende .AppImage) als „CNC.Craft_<version>_previous.AppImage“
/// daneben. Erst unter einem versteckten Namen kopieren, dann umbenennen – eine halbe Kopie sieht nie
/// wie eine fertige aus. `None`: läuft gerade selbst als Kopie, dann nichts tun (sonst Kopie auf sich selbst).
pub fn keep_copy(current: &Path, version: &str) -> std::io::Result<Option<PathBuf>> {
    let dir = current
        .parent()
        .ok_or_else(|| std::io::Error::other("no folder"))?;
    let name = copy_name(version);
    let dst = dir.join(&name);
    if dst.exists() && same_file(&dst, current) {
        return Ok(None);
    }
    let part = dir.join(format!(".{name}.part"));
    if let Err(e) = std::fs::copy(current, &part).and_then(|_| std::fs::rename(&part, &dst)) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    Ok(Some(dst))
}

/// Entfernt ältere eigene Kopien im Ordner – nie `keep`, nie die laufende Datei, nie fremde Dateien oder Links
pub fn remove_older_copies(dir: &Path, keep: &Path, running: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
        if !name.starts_with(COPY_PREFIX) || !name.ends_with(COPY_SUFFIX) {
            continue;
        }
        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) || same_file(&p, keep) || same_file(&p, running) {
            continue;
        }
        let _ = std::fs::remove_file(&p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eigener leerer Ordner je Test (ohne Zusatz-Bibliothek)
    fn test_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-craft-update-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copy_name_has_version_and_no_path() {
        assert_eq!(copy_name("0.4.4"), "CNC.Craft_0.4.4_previous.AppImage");
        assert_eq!(copy_name("0.5.0-beta.1"), "CNC.Craft_0.5.0-beta.1_previous.AppImage");
        assert!(!copy_name("1/../../x").contains('/'));
    }

    #[test]
    fn keeps_a_runnable_copy_next_to_the_appimage() {
        let d = test_dir("keep");
        let running = d.join("CNC.Craft_0.4.4_amd64.AppImage");
        std::fs::write(&running, b"old version").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&running, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let kept = keep_copy(&running, "0.4.4").unwrap().unwrap();
        assert_eq!(kept, d.join("CNC.Craft_0.4.4_previous.AppImage"));
        assert_eq!(std::fs::read(&kept).unwrap(), b"old version");
        assert_eq!(std::fs::read(&running).unwrap(), b"old version"); // Original unverändert
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&kept).unwrap().permissions().mode() & 0o111, 0o111, "copy must stay executable");
        }
        assert!(!d.join(".CNC.Craft_0.4.4_previous.AppImage.part").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn never_copies_the_running_copy_onto_itself() {
        let d = test_dir("self");
        // gestartet wurde die Kopie selbst – sie darf nicht leer überschrieben werden
        let running = d.join("CNC.Craft_0.4.4_previous.AppImage");
        std::fs::write(&running, b"still here").unwrap();
        assert!(keep_copy(&running, "0.4.4").unwrap().is_none());
        assert_eq!(std::fs::read(&running).unwrap(), b"still here");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn removes_only_older_own_copies() {
        let d = test_dir("clean");
        let running = d.join("CNC.Craft_0.4.4_amd64.AppImage");
        let keep = d.join("CNC.Craft_0.4.4_previous.AppImage");
        let older = d.join("CNC.Craft_0.4.2_previous.AppImage");
        let other = d.join("Other_1.0_previous.AppImage");
        let notes = d.join("notes.txt");
        for f in [&running, &keep, &older, &other, &notes] {
            std::fs::write(f, b"x").unwrap();
        }
        remove_older_copies(&d, &keep, &running);
        assert!(!older.exists());
        for f in [&running, &keep, &other, &notes] {
            assert!(f.exists(), "{} must stay", f.display());
        }
        // läuft eine ältere Kopie gerade selbst, bleibt sie
        let running_old = d.join("CNC.Craft_0.4.3_previous.AppImage");
        std::fs::write(&running_old, b"x").unwrap();
        remove_older_copies(&d, &keep, &running_old);
        assert!(running_old.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
