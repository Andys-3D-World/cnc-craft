//! SEITE „ANSCHLÜSSE“ ALS RUST-OBERFLÄCHE (Schalter „Rust“, `src/ui/wiringPage.ts`):
//! Rust zeichnet den Rahmen der Seite (Board-Wahl, Stufe, Bauteile, rechte Spalte mit Schritten, Pin-Tabelle,
//! Mikroschritten und Sensor-Art). Den Anschlussplan selbst (SVG aus den Board-Daten) rechnet weiter das Fenster und
//! gibt ihn fertig mit; Klicks und das Hervorheben der Kabel bleiben dort. Alle Texte kommen nur als Text hinein.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

type Opts = Vec<(String, String, bool)>;

fn options(list: Opts) -> impl IntoView {
    list.into_iter()
        .map(|(v, l, s)| view! { <option value=v selected=s>{l}</option> })
        .collect_view()
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Group {
    group: String,
    items: Opts,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Chip {
    comp: String,
    text: String,
    active: bool,
    na: bool,
    /// Farbe des Bauteils (fehlt bei „Übersicht“)
    color: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Sen {
    title: String,
    btns: Opts,
    /// [Name, Werte] – nur bei induktiven Sensoren
    volt: Option<(String, Opts)>,
    inputs: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Ms {
    title: String,
    drv_l: String,
    drivers: Opts,
    div_l: String,
    divs: Opts,
    clone: Option<(String, Opts)>,
    res: String,
    tmc: Option<String>,
    clone_on: Option<String>,
    steps: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Row {
    color: String,
    part: String,
    board: String,
    mcu: String,
    func: String,
}

/// Eine Zeile der Liste „Teile und Einkauf“
#[derive(Deserialize, Default)]
#[serde(default)]
struct Buy {
    n: usize,
    name: String,
    text: String,
    eg: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Side {
    /// "overview" | "na" | "full"
    kind: String,
    head: String,
    // Übersicht
    text: String,
    legend: Vec<(String, String)>,
    facts: Vec<(String, String)>,
    warn: String,
    // Bauteil
    sen: Option<Sen>,
    note: String,
    notes: Vec<String>,
    ms: Option<Ms>,
    beginner: bool,
    steps_t: String,
    steps: Vec<String>,
    pin_t: String,
    cols: Vec<String>,
    rows: Vec<Row>,
    pro_t: String,
    pro: Vec<String>,
    settings_t: String,
    settings: Vec<String>,
    test: Option<String>,
    buy_t: String,
    buy_intro: String,
    buy: Vec<Buy>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Page {
    board_l: String,
    makers: Vec<Group>,
    facts: String,
    pro: bool,
    beginner_t: String,
    pro_t: String,
    chips: Vec<Chip>,
    /// fertiger Anschlussplan (SVG, vom Fenster aus den Board-Daten gerechnet, Beschriftungen geschützt)
    svg: String,
    side: Side,
    foot: String,
}

fn sen_panel(s: Sen) -> impl IntoView {
    let btns = s
        .btns
        .into_iter()
        .map(|(v, l, on)| view! { <button data-sen=v class=if on { "active" } else { "" }>{l}</button> })
        .collect_view();
    let volt = s.volt.map(|(l, list)| {
        view! { <div class="wr-ms-row"><label>{l}<select id="wr-sen-volt">{options(list)}</select></label></div> }
    });
    view! {
        <div class="wr-ms"><h4>{s.title}</h4><div class="wr-level wr-sen" role="group">{btns}</div>
            {volt}
            <div class="wr-p">{format!("🔎 {}", s.inputs)}</div></div>
    }
}

fn ms_panel(m: Ms) -> impl IntoView {
    let clone = m.clone.map(
        |(l, list)| view! { <label>{l}<select id="wr-clone">{options(list)}</select></label> },
    );
    let tmc = m.tmc.map(|s| view! { <div class="wr-p">{s}</div> });
    let clone_on = m
        .clone_on
        .map(|s| view! { <div class="wr-ms-res">{format!("🔀 {s}")}</div> });
    view! {
        <div class="wr-ms"><h4>{m.title}</h4><div class="wr-ms-row">
            <label>{m.drv_l}<select id="wr-drv">{options(m.drivers)}</select></label>
            <label>{m.div_l}<select id="wr-div">{options(m.divs)}</select></label>
            {clone}
        </div><div class="wr-ms-res">{format!("🔧 {}", m.res)}</div>
        {tmc}{clone_on}
        <div class="wr-p">{m.steps}</div></div>
    }
}

fn steps_list(steps: Vec<String>) -> impl IntoView {
    let li = steps
        .into_iter()
        .map(|s| view! { <li>{s}</li> })
        .collect_view();
    view! { <ol class="wr-steps">{li}</ol> }
}

fn side_view(s: Side) -> AnyView {
    match s.kind.as_str() {
        "overview" => {
            let legend = s
                .legend
                .into_iter()
                .map(|(c, l)| view! { <span style=format!("--cc:{c}")><i></i>{l}</span> })
                .collect_view();
            let facts = s
                .facts
                .into_iter()
                .map(|(l, v)| view! { <div><b>{l}</b>{format!(" {v}")}</div> })
                .collect_view();
            view! {
                <h3>{format!("🗺️ {}", s.head)}</h3><p class="wr-p">{s.text}</p>
                <div class="wr-legend">{legend}</div>
                <div class="wr-facts">{facts}</div>
                <div class="wr-warn">{format!("⚡ {}", s.warn)}</div>
            }
            .into_any()
        }
        "na" => {
            view! { <h3>{s.head}</h3>{s.sen.map(sen_panel)}<div class="wr-note">{s.note}</div> }
                .into_any()
        }
        _ => {
            let notes = s
                .notes
                .into_iter()
                .map(|n| view! { <div class="wr-note">{format!("⚠ {n}")}</div> })
                .collect_view();
            let body = if s.beginner {
                view! { <h4>{s.steps_t}</h4>{steps_list(s.steps)} }.into_any()
            } else {
                let cols = s
                    .cols
                    .into_iter()
                    .map(|c| view! { <th>{c}</th> })
                    .collect_view();
                let rows = s
                    .rows
                    .into_iter()
                    .map(|r| {
                        view! {
                            <tr><td><i style=format!("background:{}", r.color)></i>{r.part}</td><td>{r.board}</td><td>{r.mcu}</td><td>{r.func}</td></tr>
                        }
                    })
                    .collect_view();
                let pro = (!s.pro.is_empty()).then(|| {
                    let li = s
                        .pro
                        .into_iter()
                        .map(|p| view! { <li>{p}</li> })
                        .collect_view();
                    view! { <h4>{s.pro_t}</h4><ul class="wr-pro">{li}</ul> }
                });
                view! {
                    <h4>{s.pin_t}</h4><table class="wr-table"><thead><tr>{cols}</tr></thead><tbody>{rows}</tbody></table>
                    {pro}
                    <details class="wr-details"><summary>{s.steps_t}</summary>{steps_list(s.steps)}</details>
                }
                .into_any()
            };
            let settings = (!s.settings.is_empty()).then(|| {
                let c = s
                    .settings
                    .into_iter()
                    .map(|x| view! { <code>{x}</code> })
                    .collect_view();
                view! { <h4>{s.settings_t}</h4><div class="wr-settings">{c}</div> }
            });
            let buy = (!s.buy.is_empty()).then(|| {
                let li = s
                    .buy
                    .into_iter()
                    .map(|x| {
                        let eg = x.eg.into_iter().map(|e| view! { <div class="wr-eg">{e}</div> }).collect_view();
                        view! { <li><b>{format!("{} × {}", x.n, x.name)}</b><div>{x.text}</div>{eg}</li> }
                    })
                    .collect_view();
                view! { <h4>{format!("🛒 {}", s.buy_t)}</h4><p class="wr-p">{s.buy_intro}</p><ul class="wr-buy">{li}</ul> }
            });
            let test = s
                .test
                .map(|x| view! { <div class="wr-test">{format!("✅ {x}")}</div> });
            view! { <h3>{s.head}</h3>{s.sen.map(sen_panel)}{notes}{s.ms.map(ms_panel)}{body}{settings}{buy}{test} }.into_any()
        }
    }
}

/// Seite in #wiring-page zeichnen
#[wasm_bindgen]
pub fn mount_wiring_page(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Page = parse(data)?;
    dlg::mount_page(el, move || {
        let makers = d
            .makers
            .into_iter()
            .map(|g| view! { <optgroup label=g.group>{options(g.items)}</optgroup> })
            .collect_view();
        let chips = d
            .chips
            .into_iter()
            .map(|c| {
                let mut cls = "wr-chip".to_string();
                if c.active {
                    cls.push_str(" active");
                }
                if c.na {
                    cls.push_str(" na");
                }
                let style = c.color.map(|x| format!("--cc:{x}"));
                view! { <button class=cls data-comp=c.comp style=style>{c.text}</button> }
            })
            .collect_view();
        let (beg, pro) = if d.pro {
            ("", "active")
        } else {
            ("active", "")
        };
        view! {
            <div class="wr">
                <div class="wr-top">
                    <label class="wr-boardpick">
                        <span>{d.board_l}</span>
                        <select id="wr-board">{makers}</select>
                        <em>{d.facts}</em>
                    </label>
                    <div class="wr-level" role="group">
                        <button data-level="beginner" class=beg>{format!("🙂 {}", d.beginner_t)}</button>
                        <button data-level="pro" class=pro>{format!("🛠️ {}", d.pro_t)}</button>
                    </div>
                </div>
                <div class="wr-chips">{chips}</div>
                <div class="wr-body">
                    <div class="wr-draw" inner_html=d.svg></div>
                    <div class="wr-side">{side_view(d.side)}</div>
                </div>
                <div class="wr-foot">{format!("ℹ️ {}", d.foot)}</div>
            </div>
        }
    });
    Ok(())
}
