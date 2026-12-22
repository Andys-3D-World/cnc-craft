//! WATCHED FOLDER: shows the G-code files of one folder, newest first – a file exported there by another CAM program can be
//! loaded with one click. Files are only listed and read, never changed, and nothing is loaded or started by itself.
//!
//! The folder is chosen in a dialog that this side opens, and kept here (watch.json in the app's data folder): the window
//! can neither name a folder nor a path, only a file name from the list.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EXT: [&str; 7] = ["gcode", "nc", "ngc", "tap", "gc", "cnc", "txt"];
const LIST_MAX: usize = 20;
const SIZE_MAX: u64 = 100 * 1024 * 1024;
/// a file changed later than this is probably still being written
const SETTLE: Duration = Duration::from_secs(2);

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct File {
    pub name: String,
    pub size: u64,
    /// last change in ms since 1970
    pub changed: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    dir: Option<PathBuf>,
}

fn has_ext(name: &str) -> bool {
    !name.starts_with('.') && Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| EXT.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn list(dir: &Path, now: SystemTime) -> Result<Vec<File>, String> {
    let mut v: Vec<File> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok().filter(|n| has_ext(n))?;
            let m = e.metadata().ok().filter(|m| m.is_file() && m.len() <= SIZE_MAX)?; // does not follow links
            let t = m.modified().ok()?;
            if now.duration_since(t).is_ok_and(|d| d < SETTLE) {
                return None;
            }
            Some(File { name, size: m.len(), changed: t.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64 })
        })
        .collect();
    v.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.name.cmp(&b.name)));
    v.truncate(LIST_MAX);
    Ok(v)
}

/// Content of a file from the list
pub fn read(dir: &Path, name: &str) -> Result<String, String> {
    if !has_ext(name) || Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) || name.contains(['/', '\\', ':']) {
        return Err("bad-name".into());
    }
    let p = dir.join(name);
    let m = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() > SIZE_MAX {
        return Err("bad-name".into());
    }
    fs::read(&p).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string())
}

pub fn load(store: &Path) -> Option<PathBuf> {
    let s: Saved = serde_json::from_str(&fs::read_to_string(store.join("watch.json")).ok()?).ok()?;
    s.dir
}
pub fn save(store: &Path, dir: Option<PathBuf>) -> Result<(), String> {
    fs::create_dir_all(store).map_err(|e| e.to_string())?;
    let j = serde_json::to_string(&Saved { dir }).map_err(|e| e.to_string())?;
    fs::write(store.join("watch.json"), j).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-craft-watch-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn later() -> SystemTime {
        SystemTime::now() + Duration::from_secs(10)
    }

    #[test]
    fn lists_only_finished_gcode_files() {
        let d = tmp("list");
        for n in ["a.nc", "B.GCODE", "bild.png", ".hidden.nc", "ohne"] {
            fs::write(d.join(n), "G0 X1").unwrap();
        }
        fs::create_dir(d.join("ordner.nc")).unwrap();
        let mut names: Vec<String> = list(&d, later()).unwrap().into_iter().map(|f| f.name).collect();
        names.sort();
        assert_eq!(names, ["B.GCODE", "a.nc"]);
        // just written: not yet
        assert!(list(&d, SystemTime::now()).unwrap().is_empty());
        assert!(list(&d.join("gibtsnicht"), later()).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn reads_only_inside_the_folder() {
        let d = tmp("read");
        let inner = d.join("in");
        fs::create_dir(&inner).unwrap();
        fs::write(d.join("out.nc"), "geheim").unwrap();
        fs::write(inner.join("a.nc"), "G0 X1").unwrap();
        assert_eq!(read(&inner, "a.nc").unwrap(), "G0 X1");
        for n in ["../out.nc", "in/../out.nc", "/etc/hosts", "..", "", "a.txt/..", "C:out.nc", "..\\out.nc", "passwd"] {
            assert!(read(&inner, n).is_err(), "{n}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("out.nc"), inner.join("link.nc")).unwrap();
            assert!(read(&inner, "link.nc").is_err());
            assert_eq!(list(&inner, later()).unwrap().len(), 1);
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn remembers_the_folder() {
        let d = tmp("save");
        assert_eq!(load(&d), None);
        save(&d, Some(d.clone())).unwrap();
        assert_eq!(load(&d), Some(d.clone()));
        save(&d, None).unwrap();
        assert_eq!(load(&d), None);
        let _ = fs::remove_dir_all(&d);
    }
}
