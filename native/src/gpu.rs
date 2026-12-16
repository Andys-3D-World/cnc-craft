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

/// gewählte Karte (Name) oder None = automatisch
pub fn load_choice() -> Option<String> {
    let s = std::fs::read_to_string(file()?).ok()?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    v["adapter"].as_str().filter(|s| !s.is_empty()).map(String::from)
}

pub fn save_choice(name: Option<&str>) -> Result<(), String> {
    let f = file().ok_or("no folder for settings")?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let v = serde_json::json!({ "adapter": name });
    std::fs::write(&f, v.to_string()).map_err(|e| e.to_string())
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
