//! GRAFIKKARTE WÄHLEN: Ohne eigene Wahl nimmt das Programm die stärkste (eigene Grafikkarte vor der im Prozessor, nie
//! „ohne Grafikkarte“). Wer mehrere hat – auch eine externe (eGPU) –, kann eine mit Namen festlegen; das gilt ab dem
//! nächsten Start (die Karte wird beim Öffnen des Fensters gewählt). Gespeichert in `gpu.json` neben den übrigen
//! Einstellungen des Probestücks.
use eframe::wgpu;
use std::path::PathBuf;
use std::sync::Arc;

pub const APP_ID: &str = "CNC Craft Native";

/// Schablone im Bild des Fensters (NativeOptions: 0 Bit Tiefe, 8 Bit Schablone). JEDE eigene Pipeline, die direkt ins
/// Fenster malt (egui-Callback), braucht diese Angabe, sonst bricht die Grafikkarte beim Zeichnen ab
pub const STENCIL: wgpu::TextureFormat = wgpu::TextureFormat::Stencil8;

/// Pipeline, die die Schablone benutzt
pub fn stencil(face: wgpu::StencilFaceState) -> Option<wgpu::DepthStencilState> {
    Some(wgpu::DepthStencilState {
        format: STENCIL,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask: 0xff },
        bias: Default::default(),
    })
}

/// Pipeline, die die Schablone nur duldet
pub fn stencil_off() -> Option<wgpu::DepthStencilState> {
    stencil(wgpu::StencilFaceState::IGNORE)
}

fn file() -> Option<PathBuf> {
    eframe::storage_dir(APP_ID).map(|d| d.join("gpu.json"))
}

fn stored() -> serde_json::Value {
    file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// gewählte Karte (Name) oder None = automatisch
pub fn load_choice() -> Option<String> {
    let v = stored();
    v["adapter"].as_str().filter(|s| !s.is_empty()).map(String::from)
}

/// Eine neue Wahl vergisst auch, dass es nur mit OpenGL ging (`plan`): der nächste Start versucht es wieder normal
pub fn save_choice(name: Option<&str>) -> Result<(), String> {
    write(&serde_json::json!({ "adapter": name }))
}

fn write(v: &serde_json::Value) -> Result<(), String> {
    let f = file().ok_or("no folder for settings")?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, v.to_string()).map_err(|e| e.to_string())
}

// ---------- Start auf alten Rechnern ----------
//
// Alte Grafikkarten und Treiber können den neuen Weg (Direct3D 12, Vulkan) manchmal nicht oder stürzen dabei ab. Dann nimmt
// der nächste Versuch OpenGL, das es schon viel länger gibt. In gpu.json steht dafür, ob ein Start angefangen hat und nie
// ein Bild zeigte (`starting`) und wie oft das hintereinander so war (`fails`): Einmal kann Zufall sein (Computer
// ausgeschaltet), dann versucht der übernächste Start wieder den normalen Weg; ab dem zweiten Mal bleibt es bei OpenGL.
// Auf dem Mac gibt es nur Metal, dort ist nichts zu wählen.

/// Neustart nach einem Fehler: diesen Start gleich mit OpenGL (Umgebungsvariable)
const RETRY: &str = "CNC_CRAFT_OPENGL";
const AGAIN: &str = "again";

/// So viele misslungene Starts hintereinander, dann bleibt es bei OpenGL
const FAILS: u64 = 2;
/// dieser Start nimmt OpenGL
static GL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// das Fenster hat schon einmal gezeichnet
static DREW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Soll dieser Start OpenGL nehmen, und wie viele Starts gingen bisher schief? `v` = gpu.json
fn plan(v: &serde_json::Value, retry: bool) -> (bool, u64) {
    let broken = v["starting"].as_bool() == Some(true);
    let fails = v["fails"].as_u64().unwrap_or(0).min(FAILS) + broken as u64;
    (retry || broken || fails >= FAILS, fails)
}

/// Vor dem Öffnen des Fensters: merken, dass ein Start läuft. Antwort: OpenGL nehmen?
pub fn begin() -> bool {
    if cfg!(target_os = "macos") {
        return false;
    }
    let mut v = stored();
    let (gl, fails) = plan(&v, std::env::var_os(RETRY).is_some());
    GL.store(gl, std::sync::atomic::Ordering::Relaxed);
    if !v.is_object() {
        v = serde_json::json!({});
    }
    (v["starting"], v["fails"]) = (true.into(), fails.into());
    let _ = write(&v);
    gl
}

/// Das Fenster hat gezeichnet: der Start hat geklappt
pub fn drawn() {
    DREW.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut v = stored();
    if v["starting"].as_bool() == Some(true) {
        v["starting"] = false.into();
        if !GL.load(std::sync::atomic::Ordering::Relaxed) {
            v["fails"] = 0.into();
        }
        let _ = write(&v);
    }
}

/// Ein Fehler, bevor je etwas zu sehen war? Später beendet ein Fehler das Programm wie immer, ohne neuen Start
pub fn never_drew() -> bool {
    !DREW.load(std::sync::atomic::Ordering::Relaxed)
}

/// Das Fenster ging nicht auf: noch einmal mit OpenGL starten. Falsch = geht nicht (mehr)
pub fn retry(gl: bool) -> bool {
    if gl || cfg!(target_os = "macos") {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    std::process::Command::new(exe).args(std::env::args_os().skip(1)).env(RETRY, AGAIN).spawn().is_ok()
}

/// Ist das hier dieser zweite Versuch? Der erste beendet sich gerade und darf keine Datei mehr annehmen (openfile.rs)
pub fn second_try() -> bool {
    std::env::var_os(RETRY).is_some_and(|v| v == AGAIN)
}

/// Was das Programm von der Grafikkarte verlangt: höchstens das, was sie kann. Sonst lehnt eine alte Karte ab, obwohl sie
/// alles zeichnen könnte (gebraucht werden nur einfache Puffer und Bilder)
pub fn need(gl: bool, can: wgpu::Limits) -> wgpu::Limits {
    let base = if gl { wgpu::Limits::downlevel_webgl2_defaults() } else { wgpu::Limits::default() };
    // große Bildschirme brauchen Bilder bis 8192 Punkte
    wgpu::Limits { max_texture_dimension_2d: 8192, ..base }.or_worse_values_from(&can)
}

pub fn device(a: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor { label: Some("CNC Craft"), required_limits: need(a.get_info().backend == wgpu::Backend::Gl, a.limits()), ..Default::default() }
}

/// Rangfolge: höher = stärker
pub fn rank(t: wgpu::DeviceType) -> u8 {
    match t {
        wgpu::DeviceType::DiscreteGpu => 4,
        wgpu::DeviceType::IntegratedGpu => 3,
        wgpu::DeviceType::Other => 2,
        wgpu::DeviceType::VirtualGpu => 1,
        wgpu::DeviceType::Cpu => 0,
    }
}

/// Welche Karte? `cards` = (Name, Art, kann ins Fenster zeichnen). Gewählter Name zuerst (wenn er zeichnen kann), sonst
/// die stärkste, die zeichnen kann; bei gleicher Stärke die erste (Reihenfolge des Systems)
pub fn pick(cards: &[(String, wgpu::DeviceType, bool)], wanted: Option<&str>) -> Option<usize> {
    if let Some(w) = wanted {
        if let Some(i) = cards.iter().position(|c| c.0 == w && c.2) {
            return Some(i);
        }
    }
    let mut best: Option<usize> = None;
    for (i, c) in cards.iter().enumerate() {
        if c.2 && best.is_none_or(|b| rank(c.1) > rank(cards[b].1)) {
            best = Some(i);
        }
    }
    best
}

/// Auswahl für eframe: `wanted` = gespeicherte Wahl
pub fn selector(wanted: Option<String>) -> eframe::egui_wgpu::NativeAdapterSelectorMethod {
    Arc::new(move |adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| {
        let cards: Vec<(String, wgpu::DeviceType, bool)> = adapters
            .iter()
            .map(|a| {
                let i = a.get_info();
                (i.name, i.device_type, surface.is_none_or(|s| a.is_surface_supported(s)))
            })
            .collect();
        match pick(&cards, wanted.as_deref()) {
            Some(i) => Ok(adapters[i].clone()),
            None => Err("no graphics adapter can draw into the window".into()),
        }
    })
}

/// alle Karten, die das System kennt (für die Liste im Fenster „Grafikkarte“)
pub fn list(instance: &wgpu::Instance) -> Vec<wgpu::AdapterInfo> {
    let mut v: Vec<wgpu::AdapterInfo> = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all())).iter().map(|a| a.get_info()).collect();
    // dieselbe Karte über mehrere Wege (Vulkan und GL …): nur einmal je Name und Weg
    v.dedup_by(|a, b| a.name == b.name && a.backend == b.backend);
    v
}

/// Textschlüssel zur Art der Karte
pub fn kind_key(t: wgpu::DeviceType) -> &'static str {
    match t {
        wgpu::DeviceType::DiscreteGpu => "nat.type.discrete",
        wgpu::DeviceType::IntegratedGpu => "nat.type.integrated",
        wgpu::DeviceType::VirtualGpu => "nat.type.virtual",
        wgpu::DeviceType::Cpu => "nat.type.cpu",
        wgpu::DeviceType::Other => "nat.type.other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::DeviceType::*;

    fn c(n: &str, t: wgpu::DeviceType, ok: bool) -> (String, wgpu::DeviceType, bool) {
        (n.into(), t, ok)
    }

    #[test]
    fn the_strongest_card_that_can_draw() {
        let cards = [c("Intel UHD", IntegratedGpu, true), c("llvmpipe", Cpu, true), c("RTX 4070", DiscreteGpu, true)];
        assert_eq!(pick(&cards, None), Some(2));
        // eine eigene Karte, die nicht ins Fenster zeichnen kann, zählt nicht
        let cards = [c("Intel UHD", IntegratedGpu, true), c("RTX 4070", DiscreteGpu, false)];
        assert_eq!(pick(&cards, None), Some(0));
        // zwei gleich starke: die erste
        let cards = [c("RTX 3060", DiscreteGpu, true), c("RX 7900 (eGPU)", DiscreteGpu, true)];
        assert_eq!(pick(&cards, None), Some(0));
        assert_eq!(pick(&[], None), None);
    }

    /// An old card gets fewer demands, a new one the usual ones; more than usual is never asked for
    #[test]
    fn never_asks_for_more_than_the_card_can_do() {
        let old = wgpu::Limits { max_texture_dimension_2d: 4096, max_bind_groups: 4, ..wgpu::Limits::downlevel_webgl2_defaults() };
        for gl in [false, true] {
            let n = need(gl, old.clone());
            assert!(n.check_limits(&old), "gl {gl}");
            assert_eq!(n.max_texture_dimension_2d, 4096);
        }
        let new = wgpu::Limits { max_texture_dimension_2d: 16384, ..wgpu::Limits::default() };
        let n = need(false, new);
        assert_eq!(n, wgpu::Limits { max_texture_dimension_2d: 8192, ..wgpu::Limits::default() });
    }

    /// OpenGL after a start that never drew and after an error; the next start tries the normal way once more, and only a
    /// second failure in a row keeps OpenGL
    #[test]
    fn opengl_only_after_a_failed_start() {
        let j = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        assert_eq!(plan(&serde_json::Value::Null, false), (false, 0));
        assert_eq!(plan(&j(r#"{"adapter":"RTX 3060"}"#), false), (false, 0));
        assert_eq!(plan(&j(r#"{"starting":true,"fails":0}"#), false), (true, 1));
        assert_eq!(plan(&j(r#"{"starting":false,"fails":1}"#), false), (false, 1));
        assert_eq!(plan(&j(r#"{"starting":true,"fails":1}"#), false), (true, 2));
        assert_eq!(plan(&j(r#"{"starting":false,"fails":2}"#), false), (true, 2));
        assert_eq!(plan(&serde_json::Value::Null, true), (true, 0));
    }

    #[test]
    fn a_chosen_card_wins_if_it_is_there() {
        let cards = [c("RTX 3060", DiscreteGpu, true), c("RX 7900 (eGPU)", DiscreteGpu, true), c("Intel UHD", IntegratedGpu, true)];
        assert_eq!(pick(&cards, Some("RX 7900 (eGPU)")), Some(1));
        assert_eq!(pick(&cards, Some("Intel UHD")), Some(2));
        // eGPU abgesteckt: wieder automatisch
        assert_eq!(pick(&cards[..1], Some("RX 7900 (eGPU)")), Some(0));
        // gewählt, kann aber nicht zeichnen: automatisch
        let cards = [c("RX 7900 (eGPU)", DiscreteGpu, false), c("Intel UHD", IntegratedGpu, true)];
        assert_eq!(pick(&cards, Some("RX 7900 (eGPU)")), Some(1));
    }
}
