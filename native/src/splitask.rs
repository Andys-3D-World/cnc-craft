//! GROSSES TEIL TEILEN: BIN ICH IM RICHTIGEN BETT? (split_ok in src-ui/jobflow.rs) – nur die Entscheidung. Vor „Zur
//! Maschine“ fragen, wenn das Bett das ganze Original enthält, obwohl es schon Stücke gibt, oder wenn das Stück nicht mehr
//! zum Original passt. Ohne Fugen kommt keine Frage.
use crate::project::Project;
use crate::seamcore as sc;
use crate::settings::Settings;
use crate::texts::{plain, Texts};

/// Frage: Titel, Text, Knopf „trotzdem“ (der andere ist Abbrechen und die Vorgabe)
#[derive(Debug, Clone, PartialEq)]
pub struct SplitAsk {
    pub title: String,
    pub text: String,
    pub go: String,
}

pub fn question(p: &Project, st: &Settings, tx: &Texts) -> Option<SplitAsk> {
    let a = p.active;
    if let Some(own) = sc::bed_split(p, a) {
        if !sc::piece_beds(p, own["id"].as_str().unwrap_or("")).is_empty() {
            return Some(SplitAsk {
                title: tx.t("seam.ask.srcTitle"),
                text: plain(&tx.tv("seam.ask.srcText", &[("name", crate::seamwin::bed_name(p, tx, a))])),
                go: tx.t("seam.ask.srcOk"),
            });
        }
        return None;
    }
    let (of, name) = sc::bed_piece(p, a)?;
    let src = sc::split_source(p, &of)?;
    let setup = sc::bed_split(p, src)?;
    let mut q = p.clone();
    q.active = src;
    let fp = sc::Kit::of(&q, st, tx).fingerprint(&setup);
    if fp.is_some() && setup["made"].as_str() == fp.as_deref() {
        return None;
    }
    let k = if p.bed_mode(a) == "mill" { "seam.ask.staleText" } else { "seam.ask.staleTextBeam" };
    Some(SplitAsk {
        title: tx.t("seam.ask.staleTitle"),
        text: plain(&tx.tv(k, &[("name", name), ("src", crate::seamwin::bed_name(p, tx, src))])),
        go: tx.t("seam.ask.staleOld"),
    })
}
