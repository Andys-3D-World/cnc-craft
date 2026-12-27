//! HINWEIS „UNTERSTÜTZEN“ NACH FERTIGEN JOBS (support_toast in src-ui/topw.rs): nach dem 5., 25. und 100. fertigen Job
//! 1,5 s später unten eine kleine Karte, die nach 30 s von selbst verschwindet; „Nicht mehr anzeigen“ wird gemerkt.
//! Abgebrochene Jobs und Prüf-Läufe zählen nicht. Die Karte deckt nie einen Maschinen-Knopf zu (unten links neben der
//! Leiste statt unten rechts, dort sitzt die Job-Leiste).
use crate::pagelook;
use crate::rpanel::store_keys;
use crate::settings::Settings;
use crate::theme::{self, MUTED, W};
use crate::App;
use eframe::egui::{self, vec2, RichText};
use std::time::{Duration, Instant};

const KEY_JOBS: &str = "cnc_craft_jobs_done";
const KEY_OFF: &str = "cnc_craft_support_tip_off";
const MILESTONES: [i64; 3] = [5, 25, 100];
const WAIT: Duration = Duration::from_millis(1500);
const SHOW: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Tip {
    finished: u64,
    show: Option<(i64, Instant)>,
}

impl Tip {
    pub fn open(&self) -> bool {
        self.show.is_some()
    }
}

/// Abstand der Hinweise von der Ecke unten links: neben der Werkzeugleiste, in der Simulation über den Abspiel-Knöpfen
pub fn corner(page: crate::shell::Page) -> egui::Vec2 {
    if page == crate::shell::Page::Sim { vec2(16.0, -116.0) } else { vec2(64.0, -40.0) }
}

/// neuer Stand nach einem fertigen Job und ob der Hinweis kommt
pub fn count(old: Option<&str>, off: bool) -> (i64, bool) {
    let t = old.unwrap_or("").trim_start();
    let n: i64 = t.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
    let n = n.saturating_add(1);
    (n, !off && MILESTONES.contains(&n))
}

impl App {
    pub(crate) fn support_tip(&mut self, ctx: &egui::Context) {
        if self.link.finished != self.rest.tip.finished {
            let new = self.link.finished > self.rest.tip.finished;
            self.rest.tip.finished = self.link.finished;
            if new {
                let st = Settings::load();
                let (n, show) = count(st.get(KEY_JOBS).as_deref(), st.get(KEY_OFF).as_deref() == Some("1"));
                store_keys(self, &[(KEY_JOBS, n.to_string())]);
                if show {
                    self.rest.tip.show = Some((n, Instant::now() + WAIT));
                }
            }
        }
        let Some((n, at)) = self.rest.tip.show else { return };
        let now = Instant::now();
        if now < at {
            ctx.request_repaint_after(at - now);
            return;
        }
        if now > at + SHOW {
            self.rest.tip.show = None;
            return;
        }
        // in der Ansicht für Touch-Bildschirme lägen dort die großen Knöpfe
        if self.touch.on {
            return;
        }
        ctx.request_repaint_after(at + SHOW - now + Duration::from_millis(20));
        let tx = &self.tx;
        let (mut close, mut never, mut kofi) = (false, false, false);
        egui::Area::new(egui::Id::unique("support-tip")).order(egui::Order::Foreground).anchor(egui::Align2::LEFT_BOTTOM, corner(self.st.page)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(14).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(tx.tv("support.milestone", &[("n", n.to_string())])).font(theme::font(11.4, W::Bold)));
                ui.add(egui::Label::new(RichText::new(tx.t("support.toastText")).color(MUTED)).wrap());
                ui.add_space(6.0);
                kofi = pagelook::button(ui, &tx.t("about.supportBtn"), true, false, true).clicked();
                ui.horizontal(|ui| {
                    never = pagelook::button(ui, &tx.t("support.never"), false, false, true).clicked();
                    close = pagelook::button(ui, &tx.t("upd.close"), false, false, true).clicked();
                });
            });
        });
        if kofi {
            crate::a2::open_url(crate::a2::KOFI_URL);
        }
        if never {
            store_keys(self, &[(KEY_OFF, "1".into())]);
        }
        if close || never || kofi {
            self.rest.tip.show = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn counts_like_the_app() {
        assert_eq!(count(None, false), (1, false));
        assert_eq!(count(Some("x"), false), (1, false));
        assert_eq!(count(Some("4"), false), (5, true));
        assert_eq!(count(Some("4"), true), (5, false));
        assert_eq!(count(Some("24abc"), false), (25, true));
        assert_eq!(count(Some("99"), false), (100, true));
    }
}
