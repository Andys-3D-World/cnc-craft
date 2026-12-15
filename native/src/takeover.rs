//! ERSTER START: Daten der App, die das Probestück in eigenen Dateien führt, einmal übernehmen – zuletzt benutzte Projekte
//! (recent.json), eigene Schriften (fonts/), Vorlagen der Generatoren und eigene Teil-Vorlagen (gens/oldapp.rs). Alles wird
//! nur gelesen und in die eigenen Dateien kopiert; was hier schon da ist, bleibt. Danach gilt der Merker: Gelöschtes kommt
//! beim nächsten Start nicht wieder.
use crate::natstore::Store;
use crate::settings::{self, Settings};
use crate::startpage::{self, KEEP};
use crate::{gens, user_fonts, userfonts, App};
use std::path::{Path, PathBuf};

const MARK: &str = "nat_taken_over";
const RECENT: &str = "recent.json";
const MAX_RECENT: u64 = 4 * 1024 * 1024;
/// zusammen höchstens so viel Schriften (der Start soll nicht lange stehen)
const MAX_FONT_BYTES: usize = 200 * 1024 * 1024;

/// Ordner der App; mit CNC_CRAFT_SETTINGS (Versuche) der Ordner dieser Datei
fn old_dir() -> Option<PathBuf> {
    match std::env::var_os("CNC_CRAFT_SETTINGS") {
        Some(p) => PathBuf::from(p).parent().map(Path::to_path_buf),
        None => settings::app_dir(),
    }
}

/// Liste der App hinter die eigene, nach Zeit sortiert, höchstens 12
fn recents(old: &Path, own: &mut Store) -> bool {
    let p = old.join(RECENT);
    if std::fs::metadata(&p).map_or(true, |m| m.len() > MAX_RECENT) {
        return false;
    }
    let theirs = startpage::parse(std::fs::read_to_string(&p).ok().as_deref());
    let mine = startpage::parse(own.get(startpage::KEY));
    let mut all: Vec<_> = mine.iter().chain(&theirs).cloned().collect();
    all.sort_by_key(|r| std::cmp::Reverse(r.used));
    let mut list = Vec::new();
    for r in all.into_iter().rev() {
        startpage::add(&mut list, &r.path, r.used);
    }
    list.truncate(KEEP);
    let changed = !theirs.is_empty() && list != mine;
    if changed {
        own.set(startpage::KEY, startpage::to_text(&list));
    }
    changed
}

/// Schriften kopieren, die das Probestück zeichnen kann. Gibt die Anzahl
fn fonts(old: &Path, base: &Path) -> usize {
    if old == base {
        return 0;
    }
    let have: Vec<String> = user_fonts::list(base).into_iter().map(|f| f.id).collect();
    let (mut n, mut sum) = (0, 0);
    for f in user_fonts::list(old).into_iter().filter(|f| !have.contains(&f.id)).take(user_fonts::MAX_FONTS) {
        let size = std::fs::metadata(old.join("fonts").join(format!("{}.font", f.id))).map_or(u64::MAX, |m| m.len());
        if size > user_fonts::MAX_BYTES as u64 || sum + size as usize > MAX_FONT_BYTES {
            continue;
        }
        sum += size as usize;
        let Ok(d) = user_fonts::read(old, &f.id) else { continue };
        if crate::woff::unpack(&d).is_some_and(|u| crate::textshape::check_font(&u).is_ok()) && user_fonts::add(base, &f.name, &f.alias, &d).is_ok() {
            n += 1;
        }
    }
    n
}

impl App {
    /// beim Start, vor dem ersten Projekt
    pub(crate) fn take_over(&mut self, gens_done: bool) {
        if !gens_done {
            let st = Settings::load_app();
            self.gens.take_over(st.get("cnc_craft_gen_presets").as_deref(), st.get("cnc_craft_own_parts").as_deref());
            debug_assert!(self.gens.stored.iter().any(|(k, _)| *k == gens::oldapp::MARK));
        }
        let mut own = Store::load();
        if own.get(MARK).is_some() {
            return;
        }
        if let Some(old) = old_dir() {
            recents(&old, &mut own);
            if let Some(base) = userfonts::base() {
                if fonts(&old, &base) > 0 {
                    userfonts::reload();
                }
            }
        }
        own.set(MARK, "1".into());
        let _ = own.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_merge_by_time() {
        let d = std::env::temp_dir().join(format!("cnc-takeover-{}-r", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let root = if cfg!(windows) { "C:\\p\\" } else { "/p/" };
        let e = |n: &str, t: u64| serde_json::json!({ "path": format!("{root}{n}"), "used": t, "thumb": "data:image/png;base64,AAAA" });
        let old = serde_json::json!([e("a.cncc", 50), e("b.cncc", 10), e("evil.sh", 99), { "path": "rel.cncc", "used": 98 }]).to_string();
        std::fs::write(d.join(RECENT), &old).unwrap();
        let mut own = Store::at(d.join("trial-settings.json"));
        own.set(startpage::KEY, serde_json::json!([e("c.cncc", 30), e("b.cncc", 40)]).to_string());
        assert!(recents(&d, &mut own));
        let l = startpage::parse(own.get(startpage::KEY));
        assert_eq!(l.iter().map(|r| (r.path.strip_prefix(root).unwrap(), r.used)).collect::<Vec<_>>(), [("a.cncc", 50), ("b.cncc", 40), ("c.cncc", 30)]);
        // noch einmal: nichts Neues, die Datei der App ist unverändert
        assert!(!recents(&d, &mut own));
        assert_eq!(std::fs::read_to_string(d.join(RECENT)).unwrap(), old);
        assert!(!recents(&d.join("none"), &mut own));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fonts_are_copied_not_moved() {
        let d = std::env::temp_dir().join(format!("cnc-takeover-{}-f", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (old, base) = (d.join("old"), d.join("own"));
        let data = std::fs::read(FONT).unwrap();
        user_fonts::add(&old, "Mine", "mine", &data).unwrap();
        // sieht aus wie eine Schrift, lässt sich aber nicht zeichnen: bleibt weg
        let mut bad = vec![0u8; 200];
        bad[..4].copy_from_slice(b"wOFF");
        user_fonts::add(&old, "Web", "web", &bad).unwrap();
        assert_eq!(fonts(&old, &base), 1);
        assert_eq!(user_fonts::list(&base).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Mine"]);
        assert_eq!(user_fonts::list(&old).len(), 2);
        assert_eq!(fonts(&old, &base), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
    const FONT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/lobster/Lobster-Regular.ttf");
}
