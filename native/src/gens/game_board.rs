//! SPIELBRETTER – Fenster zur Rechnung aus core/src/gameboard.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::bed_warnings;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::gameboard::{game, Game, Opts, GAMES};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

pub struct GameBoard {
    pub o: Opts,
    words: Words,
}
impl Default for GameBoard {
    fn default() -> Self {
        GameBoard { o: Opts { game: "mill".into(), size: 280.0, t: 4.0, play: 0.6, radius: 10.0, men: true, rim: true, layers: 3, tool: 0.0 }, words: Words::new("") }
    }
}
impl GameBoard {
    fn round(&self) -> bool {
        self.o.game.starts_with("solitaire")
    }
    fn mancala(&self) -> bool {
        self.o.game == "mancala"
    }
    fn made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<Game> {
        let mut g = game(&Opts { tool, ..self.o.clone() }).ok()?;
        let (i, b) = g.text;
        let (area, lines) = self.words.fit(c.tx, b, warn);
        g.pieces[i].marks.extend(area);
        g.pieces[i].lines.extend(lines);
        Some(g)
    }
}

impl Generator for GameBoard {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "gameBoard"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_game_board"
    }
    fn title_key(&self) -> &'static str {
        "gmb.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("gmb.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        let o = &mut self.o;
        take_enum(&s, "game", &mut o.game, &GAMES);
        take_num(&s, "size", &mut o.size, 120.0, 800.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 400.0);
        take_num(&s, "t", &mut o.t, 2.0, 20.0);
        take_num(&s, "play", &mut o.play, 0.1, 3.0);
        take_bool(&s, "men", &mut o.men);
        take_bool(&s, "rim", &mut o.rim);
        super::platelist::take_count(&s, "layers", &mut o.layers, 1, 8);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "game": o.game, "size": o.size, "radius": o.radius, "t": o.t, "play": o.play, "men": o.men, "rim": o.rim, "layers": o.layers });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, round, seeds) = (c.tx, self.round(), self.mancala());
        super::form::card(ui, tx, "layout");
        pick(ui, tx, "gmb-game", tx.t("gmb.game"), &mut self.o.game, &GAMES, "gmb.game.");
        let o = &mut self.o;
        if seeds {
            super::platelist::count(ui, tx.t("gmb.layers"), &mut o.layers, 1, 8);
        } else {
            check(ui, tx.t("gmb.men"), &mut o.men);
            if !round {
                check(ui, tx.t("gmb.rim"), &mut o.rim);
            }
            if o.game != "reversi" {
                hint(ui, tx.t("gmb.menHint"));
            }
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("gmb.size"), &mut o.size, 120.0, 800.0, 1.0, "mm");
        num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 400.0, 1.0, "mm");
        if round {
            hint(ui, tx.t("gmb.roundHint"));
        }
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "gmb", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        if round {
            num(ui, tx.t("gmb.play"), &mut self.o.play, 0.1, 3.0, 0.1, "mm");
        }
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.35, elev: 0.75, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(g) = self.made(tool, c, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let o = &self.o;
        let l = laid(tx, &g.pieces, c.bed);
        if g.man < 14.0 && !self.mancala() {
            warn.push(tx.tv("gmb.warnSmall", &[("d", to_fixed(g.man, 1))]));
        }
        // das Loch im O ist die engste Stelle für den Fräser
        if o.game == "ttt" && o.men && tool > g.man * 0.5 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(g.man * 0.5, 1))]));
        }
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv(if self.mancala() { "gmb.infoHoles" } else { "gmb.info" }, &[("n", n.clone()), ("c", to_fixed(g.cell, 1)), ("d", to_fixed(g.man, 1))])];
        let key = match o.game.as_str() {
            "fox" => "gmb.menFox",
            "go9" | "go13" => "gmb.menGo",
            "reversi" => "gmb.menTurn",
            "mancala" => "gmb.menSeeds",
            _ if self.round() => "gmb.menOne",
            _ => "gmb.menTwo",
        };
        info.push(tx.tv(key, &[("n", g.count.to_string()), ("m", g.other.to_string())]));
        info.push(tx.t(&format!("gmb.how.{}", o.game)));
        if self.mancala() {
            info.push(tx.tv("gmb.buildHoles", &[("h", to_fixed(o.layers as f64 * o.t, 1))]));
        } else if self.round() || o.rim {
            info.push(tx.t(if self.round() { "gmb.buildRound" } else { "gmb.build" }));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("gmb.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_game_is_complete() {
        let tx = Texts::new("en");
        for (game, parts) in GAMES.iter().zip([20, 8, 26, 42, 66, 83, 171, 16, 4, 66, 74, 12]) {
            for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
                let mut g = GameBoard::default();
                g.load(&format!(r#"{{"game":"{game}","text":"Familie","size":320}}"#));
                super::super::build3d::check_kit(&format!("{game} {mode}"), &g.made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap().pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!(o.parts.len(), parts, "{game}");
                assert!(o.warn.iter().all(|w| *w == tx.tv("sw.warn.bed", &[("n", "2".into())])), "{game} {:?}", o.warn);
            }
        }
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        let mut g = GameBoard::default();
        g.load(r#"{"game":"draughts10","size":150}"#);
        assert!(g.build(&c).warn.iter().any(|w| w.contains("mm")));
    }
}
