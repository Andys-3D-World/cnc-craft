//! UPDATES OHNE TAURI – dieselben Releases, dieselbe latest.json und derselbe Schlüssel wie bisher (src-ui/updw.rs,
//! core/src/update.rs). Ablauf: Releases über die GitHub-API lesen (höchstens einmal am Tag von selbst oder per
//! Knopf) → neuere Version zeigen → auf Klick laden, UNTERSCHRIFT PRÜFEN, dann erst installieren:
//!   - macOS: die laufende „CNC Craft.app“ ersetzen (alte erst zur Seite, bei einem Fehler zurück)
//!   - Windows: das geprüfte Setup beim Beenden starten (es ersetzt das Programm und startet es neu)
//!   - Linux: die .AppImage ersetzen, die bisherige bleibt als Kopie daneben (updatefiles.rs)
//! Läuft das Programm nicht aus einer Installation (Entwicklung, .deb), gibt es nur „Herunterladen“. Im Flatpak kommen
//! Updates über die Software-App des Systems; hier steht dann nur, dass es eine neue Version gibt.
//! Installiert wird nie von selbst und nie während eines Jobs; das Beenden geht den normalen Weg (Speichern-Frage,
//! Maschine sicher anhalten in on_exit).
use crate::natstore::Store;
use crate::settings::Settings;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as Mem};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

const REPO: &str = "Andys-3D-World/cnc-craft";
const KEY_SET: &str = "cnc_craft_update_settings";
const KEY_LAST: &str = "cnc_craft_update_last_check";
/// neueste gefundene Version – damit der Hinweis nach einem Neustart nicht verschwindet
const KEY_SEEN: &str = "cnc_craft_update_seen";
/// „einmal am Tag“ (mit etwas Luft), wie in der App
const DAY_MS: f64 = 20.0 * 3600.0 * 1000.0;
/// größer ist kein Update (die AppImage hat rund 110 MB)
const MAX_FILE: u64 = 600 * 1024 * 1024;
const MAX_JSON: u64 = 8 * 1024 * 1024;

/// Version des Programms (package.json – dort wird sie beim Release erhöht, das Packen nimmt dieselbe)
pub fn version() -> String {
    serde_json::from_str::<Value>(include_str!("../../package.json")).unwrap_or_default()["version"].as_str().unwrap_or("0.0.0").to_string()
}
/// Öffentlicher Teil des Update-Schlüssels (native/tauri.conf.json, damit unterschreibt auch das Packen)
fn pubkey() -> String {
    serde_json::from_str::<Value>(include_str!("../tauri.conf.json")).unwrap_or_default().pointer("/plugins/updater/pubkey").and_then(Value::as_str).unwrap_or_default().to_string()
}

// ------------------------------------------------------------------ Versionen und Dateien (wie updw.rs)

#[derive(Debug, PartialEq)]
struct Ver {
    nums: [u64; 3],
    pre: Vec<String>,
}

/// "v0.2.0-beta.3" → Zahlen und Zusatz; None = keine Version
fn parse_version(s: &str) -> Option<Ver> {
    let t = s.trim();
    let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
    let (num, pre) = t.split_once('-').map_or((t, ""), |(a, b)| (a, b));
    let mut nums = [0u64; 3];
    let parts: Vec<&str> = num.split('.').collect();
    if parts.len() > 3 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        nums[i] = p.parse().ok()?;
    }
    if !pre.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
        return None;
    }
    Some(Ver { nums, pre: if pre.is_empty() { vec![] } else { pre.split('.').map(String::from).collect() } })
}

/// Größer = neuer. Eine fertige Version ist neuer als ihre Beta
pub fn compare(a: &str, b: &str) -> Ordering {
    let (Some(x), Some(y)) = (parse_version(a), parse_version(b)) else { return Ordering::Equal };
    let o = x.nums.cmp(&y.nums);
    if o != Ordering::Equal {
        return o;
    }
    match (x.pre.is_empty(), y.pre.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    for (p, q) in x.pre.iter().zip(&y.pre) {
        let o = match (p.parse::<u64>(), q.parse::<u64>()) {
            (Ok(m), Ok(n)) => m.cmp(&n),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            _ => p.cmp(q),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    x.pre.len().cmp(&y.pre.len())
}

/// Die Releases heißen „v0.5.2-beta“, das Programm „0.5.2“: gleiche Zahlen = dieselbe Version, kein Update
fn newer(tag: &str, current: &str) -> bool {
    compare(tag, current) == Ordering::Greater
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub body: String,
    pub page: String,
    pub date: String,
    pub beta: bool,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub latest: Option<Release>,
    pub newer: bool,
    pub asset: Option<Asset>,
    /// latest.json dabei = Update direkt aus dem Programm möglich
    pub manifest: Option<String>,
}

/// Passende Datei zum Herunterladen für dieses System (upd_pick_asset)
fn pick_asset(assets: &[Asset], os: &str, arch: &str) -> Option<Asset> {
    let has = |end: &str| -> Vec<&Asset> { assets.iter().filter(|a| a.name.to_lowercase().ends_with(end)).collect() };
    let find = |l: &[&Asset], any: &[&str]| l.iter().find(|a| any.iter().any(|x| a.name.to_lowercase().contains(x))).map(|a| (*a).clone());
    let arm = arch == "aarch64";
    match os {
        "macos" => {
            let d = has(".dmg");
            find(&d, if arm { &["aarch64", "arm64"] } else { &["x64", "x86_64", "intel"] }).or_else(|| find(&d, &["universal"]))
        }
        "windows" | "linux" => {
            let (a, b) = if os == "windows" { (has("-setup.exe"), has(".msi")) } else { (has(".appimage"), has(".deb")) };
            let own: &[&str] = match (os, arm) {
                ("windows", true) => &["arm64"],
                ("windows", false) => &["x64", "x86_64", "amd64"],
                (_, true) => &["aarch64", "arm64"],
                _ => &["amd64", "x86_64"],
            };
            find(&a, own).or_else(|| find(&b, own)).or_else(|| a.first().map(|x| (*x).clone())).or_else(|| b.first().map(|x| (*x).clone()))
        }
        _ => None,
    }
}

/// Antwort der GitHub-API → neuestes passendes Release
fn choose(list: &Value, betas: bool, current: &str, os: &str, arch: &str) -> Found {
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let mut all: Vec<Release> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"].as_bool() != Some(true) && (betas || r["prerelease"].as_bool() != Some(true)))
        .filter(|r| parse_version(r["tag_name"].as_str().unwrap_or_default()).is_some())
        .map(|r| Release {
            tag: text(r, "tag_name"),
            name: text(r, "name"),
            body: text(r, "body").chars().take(4000).collect(),
            page: text(r, "html_url"),
            date: text(r, "published_at").chars().take(10).collect(),
            beta: r["prerelease"].as_bool() == Some(true),
            assets: r["assets"].as_array().into_iter().flatten().map(|a| Asset { name: text(a, "name"), size: a["size"].as_u64().unwrap_or(0), url: text(a, "browser_download_url") }).collect(),
        })
        .collect();
    all.sort_by(|a, b| compare(&b.tag, &a.tag));
    let Some(latest) = all.into_iter().next() else { return Found::default() };
    Found {
        newer: newer(&latest.tag, current),
        asset: pick_asset(&latest.assets, os, arch),
        manifest: latest.assets.iter().find(|a| a.name == "latest.json").map(|a| a.url.clone()).filter(|u| own_url(u)),
        latest: Some(latest),
    }
}

/// Nur Dateien aus den Releases des eigenen Repositorys (die Unterschrift wird zusätzlich geprüft)
pub fn own_url(u: &str) -> bool {
    let pre = [format!("https://github.com/{REPO}/releases/download/"), format!("https://api.github.com/repos/{REPO}/releases/assets/")];
    pre.iter().any(|p| u.strip_prefix(p.as_str()).is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)))) && !u.contains("..")
}

#[derive(Debug, PartialEq)]
struct Entry {
    version: String,
    url: String,
    signature: String,
}

/// Eintrag dieses Systems in latest.json (Aufbau von tauri-action: platforms → darwin-aarch64 …)
fn manifest_entry(m: &Value, os: &str, arch: &str, current: &str) -> Result<Entry, String> {
    let v = m["version"].as_str().unwrap_or_default().to_string();
    if !newer(&v, current) {
        return Err(format!("no newer version ({v})"));
    }
    let os = if os == "macos" { "darwin" } else { os };
    let p = &m["platforms"][format!("{os}-{arch}")];
    let (url, sig) = (p["url"].as_str().unwrap_or_default(), p["signature"].as_str().unwrap_or_default());
    if !own_url(url) {
        return Err("bad-url".into());
    }
    if sig.is_empty() {
        return Err("no signature".into());
    }
    Ok(Entry { version: v, url: url.into(), signature: sig.into() })
}

/// Unterschrift prüfen (minisign; Schlüssel und Unterschrift sind wie bei Tauri noch einmal base64)
fn verify(data: &[u8], signature: &str, key: &str) -> Result<(), String> {
    use base64::Engine;
    let dec = |s: &str| -> Result<String, String> {
        let b = base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|_| "signature: not base64".to_string())?;
        String::from_utf8(b).map_err(|_| "signature: not text".to_string())
    };
    let pk = minisign_verify::PublicKey::decode(&dec(key)?).map_err(|e| format!("key: {e}"))?;
    let sig = minisign_verify::Signature::decode(&dec(signature)?).map_err(|e| format!("signature: {e}"))?;
    pk.verify(data, &sig, true).map_err(|e| format!("signature: {e}"))
}

// ------------------------------------------------------------------ Netz

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // bleibt das Netz mitten im Herunterladen stehen, endet es mit einer Meldung
        .timeout_per_read(Some(Duration::from_secs(60)))
        .https_only(true)
        .http_status_as_error(false)
        .user_agent("CNC-Craft")
        .build()
        .into()
}

/// GET mit Obergrenze; `seen` zählt die gelesenen Bytes mit (Anzeige), `total` bekommt die angekündigte Größe
fn fetch(url: &str, accept: &str, max: u64, prog: Option<&Progress>) -> Result<Vec<u8>, String> {
    let mut res = agent().get(url).header("Accept", accept).call().map_err(|e| e.to_string())?;
    match res.status().as_u16() {
        200 => {}
        404 => return Err("repo-not-found".into()),
        403 | 429 => return Err("rate-limit".into()),
        s => return Err(format!("http-{s}")),
    }
    let total = res.body().content_length().unwrap_or(0);
    if total > max {
        return Err("file too large".into());
    }
    if let Some(p) = prog {
        p.total.store(total, Mem::Relaxed);
    }
    let mut r = res.body_mut().as_reader();
    let mut out = Vec::with_capacity(total as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() as u64 > max {
            return Err("file too large".into());
        }
        if let Some(p) = prog {
            p.done.store(out.len() as u64, Mem::Relaxed);
        }
    }
    if total > 0 && out.len() as u64 != total {
        return Err("download incomplete".into());
    }
    Ok(out)
}

pub fn check(betas: bool) -> Result<Found, String> {
    let b = fetch(&format!("https://api.github.com/repos/{REPO}/releases?per_page=20"), "application/vnd.github+json", MAX_JSON, None)?;
    let v: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
    Ok(choose(&v, betas, &version(), std::env::consts::OS, std::env::consts::ARCH))
}

// ------------------------------------------------------------------ Installieren

/// Woraus läuft das Programm? Nur diese drei lassen sich ersetzen
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    MacApp(PathBuf),
    WinSetup,
    AppImage(PathBuf),
}

/// „CNC Craft.app“ über der Programmdatei (…/CNC Craft.app/Contents/MacOS/cnc-craft-native)
fn mac_bundle(exe: &Path) -> Option<PathBuf> {
    let app = exe.parent()?.parent()?.parent()?;
    let ok = exe.parent()?.ends_with("Contents/MacOS") && app.extension().is_some_and(|e| e == "app");
    // direkt aus dem Download gestartet: macOS führt eine schreibgeschützte Kopie aus – die lässt sich nicht ersetzen
    (ok && !exe.to_string_lossy().contains("/AppTranslocation/") && !exe.starts_with("/Volumes")).then(|| app.to_path_buf())
}

/// Kennung, wenn das Programm als Flatpak läuft (native/flatpak). Die Variable allein genügt nicht: sie bliebe auch gesetzt,
/// wenn ein anderes Flatpak (z. B. ein Terminal) die AppImage startet
pub fn flatpak() -> Option<String> {
    let id = std::env::var("FLATPAK_ID").ok()?;
    (id.ends_with("cnc-craft") && Path::new("/.flatpak-info").exists()).then_some(id)
}

pub fn target() -> Option<Target> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        return mac_bundle(&exe).map(Target::MacApp);
    }
    if cfg!(windows) {
        // Das Setup legt „uninstall.exe“ neben das Programm; ohne sie (Entwicklung, entpackt, .msi) nichts ersetzen
        return exe.parent().filter(|d| d.join("uninstall.exe").is_file()).map(|_| Target::WinSetup);
    }
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()).map(Target::AppImage)
}

/// Was beim Beenden noch zu tun ist
#[derive(Clone, Debug, PartialEq)]
pub enum AtExit {
    /// das (schon ersetzte) Programm wieder starten
    Restart(PathBuf),
    /// geprüftes Windows-Setup starten
    Setup(PathBuf),
}

fn io(what: &str, e: std::io::Error) -> String {
    format!("{what}: {e}")
}

/// .app aus dem tar.gz neben die alte legen und tauschen. Klappt etwas nicht, steht die alte wieder da
fn swap_app(app: &Path, tgz: &[u8]) -> Result<(), String> {
    let dir = app.parent().ok_or("no folder")?;
    let tmp = dir.join(format!(".cnc-craft-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir(&tmp).map_err(|e| io("no write access", e))?;
    let res = (|| {
        let new_dir = tmp.join("new");
        std::fs::create_dir(&new_dir).map_err(|e| io("folder", e))?;
        // tar::unpack legt nichts außerhalb des Zielordners ab
        let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(tgz));
        ar.set_preserve_permissions(true);
        ar.unpack(&new_dir).map_err(|e| io("unpack", e))?;
        let apps: Vec<PathBuf> = std::fs::read_dir(&new_dir).map_err(|e| io("folder", e))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "app")).collect();
        let [fresh] = &apps[..] else { return Err("the archive holds no single app".to_string()) };
        let runs = std::fs::read_dir(fresh.join("Contents/MacOS")).is_ok_and(|mut d| d.next().is_some());
        if !runs || !fresh.join("Contents/Info.plist").is_file() {
            return Err("the archive holds no complete app".into());
        }
        let old = tmp.join("old.app");
        std::fs::rename(app, &old).map_err(|e| io("no write access", e))?;
        if let Err(e) = std::fs::rename(fresh, app) {
            std::fs::rename(&old, app).map_err(|e2| format!("{e}; the previous version is in {}: {e2}", old.display()))?;
            return Err(io("replace", e));
        }
        Ok(())
    })();
    // den Zwischenordner nur aufräumen, wenn das Programm wirklich an seinem Platz steht
    if app.exists() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    res
}

/// .AppImage ersetzen; die bisherige bleibt als Kopie daneben. Rückgabe: Name der Kopie
fn swap_appimage(cur: &Path, bytes: &[u8], old_version: &str) -> Result<String, String> {
    if !bytes.starts_with(b"\x7fELF") {
        return Err("not an AppImage".into());
    }
    let kept = crate::updatefiles::keep_copy(cur, old_version).map_err(|e| format!("keep-copy: {e}"))?;
    let part = cur.with_extension("AppImage.part");
    let put = || -> std::io::Result<()> {
        let perm = std::fs::metadata(cur)?.permissions();
        std::fs::write(&part, bytes)?;
        std::fs::set_permissions(&part, perm)?;
        std::fs::rename(&part, cur) // in einem Zug: es gibt nie eine halbe Datei unter dem echten Namen
    };
    if let Err(e) = put() {
        let _ = std::fs::remove_file(&part);
        if let Some(k) = &kept {
            let _ = std::fs::remove_file(k);
        }
        return Err(io("replace", e));
    }
    let Some(k) = kept else { return Ok(String::new()) };
    if let Some(d) = k.parent() {
        crate::updatefiles::remove_older_copies(d, &k, cur);
    }
    Ok(k.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// Fertig: Version, Name der Kopie (nur AppImage) und was beim Beenden zu tun ist
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub version: String,
    pub kept: String,
    pub at_exit: AtExit,
}

fn install(manifest: &str, target: &Target, prog: &Progress) -> Result<Installed, String> {
    if !own_url(manifest) {
        return Err("bad-url".into());
    }
    let m: Value = serde_json::from_slice(&fetch(manifest, "application/octet-stream", MAX_JSON, None)?).map_err(|e| e.to_string())?;
    let e = manifest_entry(&m, std::env::consts::OS, std::env::consts::ARCH, &version())?;
    let bytes = fetch(&e.url, "application/octet-stream", MAX_FILE, Some(prog))?;
    verify(&bytes, &e.signature, &pubkey())?; // vorher wird nichts ausgepackt, geschrieben oder gestartet
    put(target, &bytes, e.version)
}

/// Geprüfte Datei einsetzen
fn put(target: &Target, bytes: &[u8], version: String) -> Result<Installed, String> {
    let mut kept = String::new();
    let at_exit = match target {
        Target::MacApp(app) => {
            swap_app(app, bytes)?;
            AtExit::Restart(app.clone())
        }
        Target::AppImage(p) => {
            kept = swap_appimage(p, bytes, &self::version())?;
            AtExit::Restart(p.clone())
        }
        Target::WinSetup => {
            if !bytes.starts_with(b"MZ") {
                return Err("not a setup file".into());
            }
            // eigener, frischer Ordner: das Setup lädt keine fremden Dateien aus dem Download-Ordner nach
            let dir = std::env::temp_dir().join(format!("cnc-craft-update-{}-{}", std::process::id(), now_ms() as u64));
            std::fs::create_dir(&dir).map_err(|e| io("folder", e))?;
            let f = dir.join("CNC-Craft-setup.exe");
            std::fs::write(&f, bytes).map_err(|e| io("write", e))?;
            AtExit::Setup(f)
        }
    };
    Ok(Installed { version, kept, at_exit })
}

/// Ganz am Ende von on_exit (Maschinen sind angehalten und getrennt)
pub fn finish(a: &AtExit) {
    let r = match a {
        AtExit::Restart(p) if cfg!(target_os = "macos") => {
            // kurz warten, bis dieses Programm wirklich weg ist; der Pfad geht als eigenes Argument, nie als Befehlstext
            std::process::Command::new("/bin/sh").args(["-c", "sleep 1; exec /usr/bin/open -n \"$0\""]).arg(p).spawn()
        }
        AtExit::Restart(p) => std::process::Command::new(p).spawn(),
        // /P = nur Fortschritt zeigen, /R = danach starten, /UPDATE = Einstellungen und Verknüpfungen behalten (NSIS-Vorlage)
        AtExit::Setup(p) => std::process::Command::new(p).args(["/P", "/UPDATE", "/R"]).spawn(),
    };
    if let Err(e) = r {
        eprintln!("update: {e}");
    }
}

// ------------------------------------------------------------------ Zustand im Programm

#[derive(Default, Debug)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
}

enum Job {
    Check(Receiver<Result<Found, String>>, bool),
    Install(Receiver<Result<Installed, String>>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub auto: bool,
    pub betas: bool,
}

#[derive(Default)]
pub struct Upd {
    job: Option<Job>,
    pub found: Option<Found>,
    /// Text unter dem Such-Knopf
    pub status: String,
    /// Text unter „Jetzt aktualisieren“
    pub note: String,
    pub prog: Arc<Progress>,
    pub at_exit: Option<AtExit>,
    /// zum Beenden auffordern, sobald der Text lesbar war
    close_at: Option<f64>,
    started: bool,
}

/// Ergebnis eines Bildes: Zeilen fürs Protokoll, und ob das Programm jetzt beendet werden soll
#[derive(Default)]
pub struct Step {
    pub log: Vec<String>,
    pub close: bool,
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}
pub fn prefs(st: &Settings) -> Prefs {
    let v: Value = st.get(KEY_SET).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    Prefs { auto: v["auto"].as_bool().unwrap_or(true), betas: v["betas"].as_bool().unwrap_or(true) }
}
fn skip(st: &Settings) -> String {
    st.get(KEY_SET).and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["skip"].as_str().map(String::from)).unwrap_or_default()
}
/// Ein Feld der Update-Einstellungen ändern (die anderen bleiben)
pub fn save_pref(key: &str, val: Value) {
    let mut v: Value = Settings::load().get(KEY_SET).and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
    v[key] = val;
    let mut s = Store::load();
    s.set(KEY_SET, v.to_string());
    let _ = s.save();
}
fn err_key(e: &str) -> &'static str {
    match e {
        "repo-not-found" => "upd.err.repo",
        "rate-limit" => "upd.err.rate",
        _ => "upd.err.net",
    }
}
/// heute schon geprüft? Gespeichert ist „Zeit Version“; hat eine andere Version geprüft
/// (Probelauf und eingebaute App teilen die Einstellungen), zählt das nicht
fn due(last: Option<String>, now: f64, cur: &str) -> bool {
    let t = last.unwrap_or_default();
    let mut it = t.split_whitespace();
    let l: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    if it.next().is_some_and(|v| v != cur) {
        return true;
    }
    // eine Uhrzeit in der Zukunft (Uhr verstellt) sperrt die Prüfung nicht für immer
    now - l >= DAY_MS || l > now
}
/// Schon früher eine neuere Version gefunden (und nicht übersprungen)? Dann beim Start gleich wieder suchen
fn known_newer(seen: Option<String>, skip: &str, cur: &str) -> bool {
    seen.is_some_and(|t| t != skip && newer(&t, cur))
}
pub fn mb(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1048576.0)
}

impl Upd {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn installing(&self) -> bool {
        matches!(self.job, Some(Job::Install(_)))
    }
    /// Neue Version für den Knopf oben (übersprungene nicht)
    pub fn pill(&self) -> Option<&str> {
        let f = self.found.as_ref().filter(|f| f.newer)?;
        f.latest.as_ref().map(|l| l.tag.as_str())
    }

    pub fn start_check(&mut self, ctx: &eframe::egui::Context, betas: bool, quiet: bool) {
        if self.busy() || self.at_exit.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(check(betas));
            c.request_repaint();
        });
        self.job = Some(Job::Check(rx, quiet));
    }

    pub fn start_install(&mut self, ctx: &eframe::egui::Context) {
        let (Some(m), Some(t)) = (self.found.as_ref().and_then(|f| f.manifest.clone()), target()) else { return };
        if self.busy() || self.at_exit.is_some() {
            return;
        }
        self.prog = Arc::default();
        let (tx, rx) = channel();
        let (c, p) = (ctx.clone(), self.prog.clone());
        std::thread::spawn(move || {
            let _ = tx.send(install(&m, &t, &p));
            c.request_repaint();
        });
        self.job = Some(Job::Install(rx));
    }

    /// Jedes Bild: beim Start einmal still prüfen, Antworten abholen. `job` = Maschine arbeitet gerade
    pub fn poll(&mut self, ctx: &eframe::egui::Context, tx: &crate::texts::Texts, job: bool) -> Step {
        let mut out = Step::default();
        if !self.started && ctx.input(|i| i.time) > 4.0 {
            self.started = true;
            let st = Settings::load();
            let p = prefs(&st);
            let again = due(st.get(KEY_LAST), now_ms(), &version()) || known_newer(st.get(KEY_SEEN), &skip(&st), &version());
            if p.auto && again && !cfg!(test) {
                self.start_check(ctx, p.betas, true);
            }
        } else if !self.started {
            ctx.request_repaint_after(Duration::from_millis(4100));
        }
        match self.job.take() {
            Some(Job::Check(rx, quiet)) => match rx.try_recv() {
                Ok(Ok(f)) => self.checked(f, quiet, tx, &mut out),
                Ok(Err(_)) if quiet => {} // offline o. Ä. – beim Start nicht stören
                Ok(Err(e)) => self.status = tx.t(err_key(&e)),
                Err(std::sync::mpsc::TryRecvError::Empty) => self.job = Some(Job::Check(rx, quiet)),
                Err(_) => {}
            },
            Some(Job::Install(rx)) => match rx.try_recv() {
                Ok(Ok(i)) => {
                    out.log.push(tx.tv("upd.log.installed", &[("v", i.version.clone())]));
                    self.note = tx.t("upd.restarting");
                    if !i.kept.is_empty() {
                        let k = tx.tv("upd.keptOld", &[("f", i.kept.clone())]);
                        self.note = format!("{} {k}", self.note);
                        out.log.push(k);
                    }
                    self.at_exit = Some(i.at_exit);
                    self.close_at = Some(now_ms() + if i.kept.is_empty() { 1200.0 } else { 5000.0 });
                }
                Ok(Err(e)) => {
                    self.note = match e.strip_prefix("keep-copy:") {
                        Some(r) => tx.tv("upd.keepErr", &[("e", r.trim().to_string())]),
                        None => tx.tv("upd.installErr", &[("e", e)]),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    let (d, t) = (self.prog.done.load(Mem::Relaxed), self.prog.total.load(Mem::Relaxed));
                    let tail = if t > 0 { format!("{} %", d * 100 / t) } else { mb(d) };
                    self.note = format!("{} {tail}", tx.t("upd.installing"));
                    ctx.request_repaint_after(Duration::from_millis(150));
                    self.job = Some(Job::Install(rx));
                }
                Err(_) => self.note = tx.tv("upd.installErr", &[("e", "thread".into())]),
            },
            None => {}
        }
        if let Some(at) = self.close_at {
            if job {
                // inzwischen läuft ein Job: nie von selbst beenden – das Update gilt beim nächsten Beenden
                self.close_at = None;
                self.note = tx.t("upd.jobRunning");
            } else if now_ms() >= at {
                self.close_at = None;
                out.close = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        out
    }

    fn checked(&mut self, f: Found, quiet: bool, tx: &crate::texts::Texts, out: &mut Step) {
        let mut s = Store::load();
        s.set(KEY_LAST, format!("{} {}", now_ms() as u64, version()));
        if let Some(l) = &f.latest {
            s.set(KEY_SEEN, l.tag.clone());
        }
        let _ = s.save();
        self.status = match &f.latest {
            None => tx.t("upd.noReleases"),
            Some(_) if !f.newer => tx.tv("upd.upToDate", &[("v", version())]),
            Some(l) => tx.tv("upd.available", &[("v", l.tag.clone()), ("cur", version())]),
        };
        if quiet {
            match f.latest.as_ref().filter(|l| f.newer && l.tag != skip(&Settings::load())) {
                Some(l) => out.log.push(tx.tv("upd.log.found", &[("v", l.tag.clone())])),
                None => return, // nichts Neues (oder übersprungen): beim Start nichts zeigen
            }
        }
        self.found = Some(f);
    }

    /// Beenden wurde abgebrochen (Speichern-Frage): das neue Programm startet dann nicht mehr von selbst
    // noch ungerufen: das Programm fragt beim Beenden noch nicht nach dem Speichern
    #[allow(dead_code)]
    pub fn close_cancelled(&mut self) {
        if let Some(AtExit::Restart(_)) = self.at_exit {
            self.at_exit = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    #[test]
    fn versions_like_the_app() {
        let gt = |a: &str, b: &str| assert_eq!((compare(a, b), compare(b, a)), (Ordering::Greater, Ordering::Less), "{a} > {b}");
        gt("v0.5.3", "0.5.2");
        gt("0.10.0", "0.9.9");
        gt("1.0.0", "1.0.0-beta.9");
        gt("1.0.0-beta.10", "1.0.0-beta.9");
        gt("1.0.0-beta.1", "1.0.0-beta");
        gt("1.0.0-rc", "1.0.0-beta");
        assert_eq!(compare("quatsch", "1.0.0"), Ordering::Equal);
        // Release-Namen des Projekts: gleiche Zahlen sind kein Update, die nächste Version schon
        assert!(!newer("v0.5.2-beta", "0.5.2"));
        assert!(newer("v0.5.3-beta", "0.5.2"));
    }

    fn release(tag: &str, pre: bool, draft: bool) -> Value {
        let a = |n: &str| json!({ "name": n, "size": 5, "browser_download_url": format!("https://github.com/{REPO}/releases/download/{tag}/{n}") });
        json!({ "tag_name": tag, "name": tag, "body": "x", "html_url": "https://github.com/", "draft": draft, "prerelease": pre, "published_at": "2026-12-10T10:50:57Z",
            "assets": [a("CNC.Craft_1_aarch64.dmg"), a("CNC.Craft_1_x64.dmg"), a("CNC.Craft_1_x64-setup.exe"), a("CNC.Craft_1_x64_en-US.msi"), a("CNC.Craft_1_amd64.AppImage"), a("CNC.Craft_1_amd64.deb"), a("latest.json")] })
    }

    #[test]
    fn newest_release_and_file_for_each_system() {
        let l = json!([release("v0.5.2-beta", false, false), release("v0.6.0-beta", true, false), release("v0.9.0", false, true), release("nightly", false, false)]);
        let f = choose(&l, true, "0.5.2", "macos", "aarch64");
        assert_eq!((f.latest.as_ref().unwrap().tag.as_str(), f.newer), ("v0.6.0-beta", true));
        assert_eq!(f.asset.unwrap().name, "CNC.Craft_1_aarch64.dmg");
        assert!(f.manifest.unwrap().ends_with("/latest.json"));
        // ohne Betas bleibt die 0.5.2 – kein Update
        assert!(!choose(&l, false, "0.5.2", "macos", "aarch64").newer);
        for (os, arch, want) in [("macos", "x86_64", "CNC.Craft_1_x64.dmg"), ("windows", "x86_64", "CNC.Craft_1_x64-setup.exe"), ("linux", "x86_64", "CNC.Craft_1_amd64.AppImage")] {
            assert_eq!(choose(&l, true, "0.1.0", os, arch).asset.unwrap().name, want);
        }
        assert_eq!(choose(&json!([]), true, "0.5.2", "macos", "aarch64"), Found::default());
        assert_eq!(choose(&json!({"message": "x"}), true, "0.5.2", "macos", "aarch64"), Found::default());
    }

    #[test]
    fn only_own_addresses() {
        assert!(own_url(&format!("https://github.com/{REPO}/releases/download/v0.4.3/latest.json")));
        assert!(own_url(&format!("https://api.github.com/repos/{REPO}/releases/assets/859789091")));
        for u in [
            format!("https://github.com/{REPO}/releases/download/v1/../../../other/latest.json"),
            format!("https://github.com/{REPO}/releases/download/%2e%2e/x/latest.json"),
            format!("https://github.com/{REPO}/releases/download/v1/latest.json?x=1"),
            format!("http://github.com/{REPO}/releases/download/v1/latest.json"),
            format!("https://evil.example/{REPO}/releases/download/v1/latest.json"),
            format!("https://github.com/{REPO}/releases/download/"),
        ] {
            assert!(!own_url(&u), "{u}");
        }
    }

    #[test]
    fn manifest_must_be_newer_signed_and_ours() {
        let url = format!("https://api.github.com/repos/{REPO}/releases/assets/1");
        let m = |v: &str, url: &str, sig: &str| json!({ "version": v, "platforms": { "darwin-aarch64": { "url": url, "signature": sig } } });
        assert_eq!(manifest_entry(&m("0.6.0", &url, "s"), "macos", "aarch64", "0.5.2").unwrap().version, "0.6.0");
        assert!(manifest_entry(&m("0.5.2", &url, "s"), "macos", "aarch64", "0.5.2").is_err());
        assert!(manifest_entry(&m("0.5.1", &url, "s"), "macos", "aarch64", "0.5.2").is_err()); // nie zurück
        assert!(manifest_entry(&m("0.6.0", "https://evil.example/x", "s"), "macos", "aarch64", "0.5.2").is_err());
        assert!(manifest_entry(&m("0.6.0", &url, ""), "macos", "aarch64", "0.5.2").is_err());
        assert!(manifest_entry(&m("0.6.0", &url, "s"), "linux", "x86_64", "0.5.2").is_err());
    }

    /// Wegwerf-Schlüssel: (öffentlicher Teil, Unterschrift) im Format von Tauri
    fn sign(data: &[u8]) -> (String, String) {
        let kp = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap();
        let sig = minisign::sign(Some(&kp.pk), &kp.sk, std::io::Cursor::new(data), Some("test"), None).unwrap().into_string();
        let b = |s: String| base64::engine::general_purpose::STANDARD.encode(s);
        (b(kp.pk.to_box().unwrap().into_string()), b(sig))
    }

    #[test]
    fn signature_is_checked() {
        let (pk, sig) = sign(b"update");
        assert_eq!(verify(b"update", &sig, &pk), Ok(()));
        assert!(verify(b"updatf", &sig, &pk).is_err()); // eine Stelle anders
        assert!(verify(b"update", &sig, &pubkey()).is_err()); // fremder Schlüssel
        assert!(verify(b"update", "", &pk).is_err());
        assert!(verify(b"update", "%%%", &pk).is_err());
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-native-upd-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn tgz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (n, b) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(b.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            t.append_data(&mut h, n, *b).unwrap();
        }
        t.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn mac_app_is_swapped_or_stays_as_it_was() {
        let d = dir("app");
        let app = d.join("CNC Craft.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/MacOS/old"), b"old").unwrap();
        let good = tgz(&[("CNC Craft.app/Contents/Info.plist", b"i"), ("CNC Craft.app/Contents/MacOS/new", b"new")]);
        // kaputt, unvollständig, abgeschnitten: alles bleibt
        for bad in [b"nix".to_vec(), tgz(&[("readme", b"x")]), tgz(&[("CNC Craft.app/Contents/Info.plist", b"i")]), good[..good.len() / 2].to_vec()] {
            assert!(swap_app(&app, &bad).is_err());
            assert_eq!(std::fs::read(app.join("Contents/MacOS/old")).unwrap(), b"old");
        }
        let i = put(&Target::MacApp(app.clone()), &good, "9.0.0".into()).unwrap();
        assert_eq!(i.at_exit, AtExit::Restart(app.clone()));
        assert_eq!(std::fs::read(app.join("Contents/MacOS/new")).unwrap(), b"new");
        assert!(!app.join("Contents/MacOS/old").exists());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "no leftovers next to the app");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn appimage_keeps_the_old_version_as_a_copy() {
        let d = dir("img");
        let cur = d.join("CNC.Craft_amd64.AppImage");
        std::fs::write(&cur, b"\x7fELF old").unwrap();
        assert!(swap_appimage(&cur, b"<html>", "0.5.2").is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        assert_eq!(swap_appimage(&cur, b"\x7fELF new", "0.5.2").unwrap(), "CNC.Craft_0.5.2_previous.AppImage");
        assert_eq!(std::fs::read(&cur).unwrap(), b"\x7fELF new");
        assert_eq!(std::fs::read(d.join("CNC.Craft_0.5.2_previous.AppImage")).unwrap(), b"\x7fELF old");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn finds_the_bundle_only_where_it_can_be_replaced() {
        let b = |p: &str| mac_bundle(Path::new(p));
        assert_eq!(b("/Applications/CNC Craft.app/Contents/MacOS/cnc-craft-native"), Some(PathBuf::from("/Applications/CNC Craft.app")));
        assert_eq!(b("/Users/x/cnc-craft/native/target/release/cnc-craft-native"), None);
        assert_eq!(b("/private/var/folders/x/AppTranslocation/1/d/CNC Craft.app/Contents/MacOS/c"), None);
        assert_eq!(b("/Volumes/CNC Craft/CNC Craft.app/Contents/MacOS/c"), None);
    }

    #[test]
    fn checks_once_a_day() {
        assert!(due(None, 1e12, "0.6.3"));
        assert!(!due(Some("999999999000".into()), 1e12, "0.6.3")); // old entry without a version
        assert!(due(Some(format!("{}", 1e12 - DAY_MS)), 1e12, "0.6.3"));
        assert!(due(Some("9e12".into()), 1e12, "0.6.3")); // clock was wrong
        assert!(!due(Some("999999999000 0.6.3".into()), 1e12, "0.6.3"));
        // a test run of 0.6.4 checked a minute ago: the installed 0.6.3 still checks
        assert!(due(Some("999999999000 0.6.4".into()), 1e12, "0.6.3"));
    }

    #[test]
    fn a_found_update_is_looked_for_again_after_a_restart() {
        assert!(known_newer(Some("v0.6.4-beta".into()), "", "0.6.3"));
        assert!(!known_newer(Some("v0.6.4-beta".into()), "", "0.6.4"));
        assert!(!known_newer(Some("v0.6.4-beta".into()), "v0.6.4-beta", "0.6.3")); // skipped
        assert!(!known_newer(None, "", "0.6.3"));
    }

    #[test]
    fn texts_exist_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for k in [
                "upd.title", "upd.auto", "upd.betas", "upd.check", "upd.checking", "upd.upToDate", "upd.noReleases", "upd.available", "upd.download", "upd.install", "upd.installing",
                "upd.restarting", "upd.installErr", "upd.keptOld", "upd.keepErr", "upd.jobRunning", "upd.log.installed", "upd.noAsset", "upd.page", "upd.skip", "upd.skipped", "upd.after.dl",
                "upd.after.page", "upd.pillTip", "upd.err.repo", "upd.err.rate", "upd.err.net", "upd.log.found", "upd.version",
            ] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
    }

    /// Ein Entwurf vor dem Veröffentlichen: alle Dateien liegen in CNC_DRAFT, CNC_OLD_APP ist eine KOPIE der alten Mac-App.
    /// Jede Unterschrift muss stimmen und in latest.json stehen; danach wird die Kopie ersetzt
    /// (CNC_DRAFT=… CNC_OLD_APP=… cargo test --release -- --ignored draft_release)
    #[test]
    #[ignore]
    fn draft_release_is_complete_and_replaces_the_old_app() {
        let d = PathBuf::from(std::env::var_os("CNC_DRAFT").expect("CNC_DRAFT"));
        let m: Value = serde_json::from_slice(&std::fs::read(d.join("latest.json")).unwrap()).unwrap();
        let listed: Vec<&str> = m["platforms"].as_object().unwrap().values().map(|p| p["signature"].as_str().unwrap()).collect();
        let sigs: Vec<PathBuf> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "sig")).collect();
        assert_eq!(sigs.len(), 7);
        for s in &sigs {
            let sig = std::fs::read_to_string(s).unwrap();
            assert_eq!(verify(&std::fs::read(s.with_extension("")).unwrap(), sig.trim(), &pubkey()), Ok(()), "{}", s.display());
            assert!(listed.contains(&sig.trim()), "{}", s.display());
        }
        for (os, arch) in [("macos", "aarch64"), ("macos", "x86_64"), ("windows", "x86_64"), ("linux", "x86_64")] {
            assert_eq!(manifest_entry(&m, os, arch, "0.5.2").unwrap().version, version());
        }
        let app = PathBuf::from(std::env::var_os("CNC_OLD_APP").expect("CNC_OLD_APP"));
        assert!(!app.starts_with("/Applications"), "only a copy");
        let tgz = std::fs::read(d.join(format!("CNC.Craft_{}_{}.app.tar.gz", version(), if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" }))).unwrap();
        swap_app(&app, &tgz).unwrap();
        assert!(app.join("Contents/MacOS/cnc-craft").is_file());
    }

    /// Mit Internet: das echte letzte Release lesen und seine Unterschrift mit dem echten Schlüssel prüfen
    /// (cargo test --release -- --ignored real_release)
    #[test]
    #[ignore]
    fn real_release_is_signed_with_our_key() {
        let f = check(true).unwrap();
        let m: Value = serde_json::from_slice(&fetch(&f.manifest.unwrap(), "application/octet-stream", MAX_JSON, None).unwrap()).unwrap();
        for (os, arch) in [("macos", "aarch64"), ("windows", "x86_64")] {
            let e = manifest_entry(&m, os, arch, "0.0.1").unwrap();
            let p = Progress::default();
            let b = fetch(&e.url, "application/octet-stream", MAX_FILE, Some(&p)).unwrap();
            assert_eq!(verify(&b, &e.signature, &pubkey()), Ok(()), "{os}");
            assert_eq!(p.done.load(Mem::Relaxed), b.len() as u64);
            if os == "macos" {
                let d = dir("real");
                let app = d.join("CNC Craft.app");
                std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
                put(&Target::MacApp(app.clone()), &b, e.version).unwrap();
                assert!(app.join("Contents/Info.plist").is_file());
                let _ = std::fs::remove_dir_all(&d);
            }
        }
    }
}
