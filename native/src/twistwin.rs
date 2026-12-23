//! GEDREHTER STAB (Extras → Zier-Fräsen): Fenster zur Rechnung core/src/twistrod.rs. Links die Werte, rechts der Stab in 3D.
//! „Weiter zum 3D-Fräsen“ öffnet ihn im vorhandenen Fenster (modelwin.rs) gleich „Rundum“ an der Drehachse; gerechnet und
//! geprüft wird dort wie bei jedem Modell. Hier geht nichts an die Maschine. Wahlweise als STL speichern.
use crate::gens::{form, num, pick, stage};
use crate::jsmath::to_fixed;
use crate::meshview::{Item, MeshView, T};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::twistrod::{fewest, Rod, DIRS, SHAPES};
use crate::App;
use eframe::egui;
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_twist_rod";
/// Punkte im Netz: zum Ansehen und zum Fräsen (ab 400 000 Dreiecken ließe das Bild im 3D-Fräsen welche aus)
const LOOK: usize = 120_000;
const MILL: usize = 190_000;
/// so viel bleibt in der Mitte höchstens als unberührter Kern stehen (Vorgabe im 3D-Fräsen)
const CORE: f64 = 6.0;

pub fn defaults() -> Rod {
    Rod { len: 300.0, d0: 40.0, d1: 40.0, shape: "rope".into(), n: 3, depth: 35.0, width: 60.0, turns: 2.0, dir: "right".into(), end0: 25.0, end1: 25.0, run: 12.0 }
}

/// gespeicherte Werte; was fehlt oder nicht stimmt, wird zur Vorgabe
pub fn load(saved: Option<&str>) -> Rod {
    let d = defaults();
    let Some(v) = saved.and_then(|s| serde_json::from_str::<Value>(s).ok()) else { return d };
    let n = |k: &str, d: f64| v[k].as_f64().filter(|x| x.is_finite()).unwrap_or(d);
    let one = |k: &str, l: &[&str], d: &str| v[k].as_str().filter(|x| l.contains(x)).unwrap_or(d).to_string();
    clamp(&Rod {
        len: n("len", d.len),
        d0: n("d0", d.d0),
        d1: n("d1", d.d1),
        shape: one("shape", &SHAPES, &d.shape),
        n: n("n", d.n as f64).clamp(1.0, 32.0) as usize,
        depth: n("depth", d.depth),
        width: n("width", d.width),
        turns: n("turns", d.turns),
        dir: one("dir", &DIRS, &d.dir),
        end0: n("end0", d.end0),
        end1: n("end1", d.end1),
        run: n("run", d.run),
    })
}
pub fn stored(r: &Rod) -> String {
    json!({
        "len": r.len, "d0": r.d0, "d1": r.d1, "shape": r.shape, "n": r.n, "depth": r.depth, "width": r.width, "turns": r.turns,
        "dir": r.dir, "end0": r.end0, "end1": r.end1, "run": r.run,
    })
    .to_string()
}

/// alle Werte in ihren Grenzen; die runden Enden lassen immer ein Stück für die Windung frei
pub fn clamp(r: &Rod) -> Rod {
    let len = r.len.clamp(20.0, 3000.0);
    let most = len - 10.0;
    let end0 = r.end0.clamp(0.0, most);
    Rod {
        len,
        d0: r.d0.clamp(5.0, 400.0),
        d1: r.d1.clamp(5.0, 400.0),
        n: r.n.clamp(fewest(&r.shape), 32),
        depth: r.depth.clamp(5.0, 70.0),
        width: r.width.clamp(10.0, 95.0),
        turns: r.turns.clamp(0.0, 60.0),
        end0,
        end1: r.end1.clamp(0.0, most - end0),
        run: r.run.clamp(0.5, 500.0),
        ..r.clone()
    }
}

/// eine Stelle nach dem Komma, ohne „.0“
fn mm(v: f64) -> String {
    to_fixed(v, 1).trim_end_matches(".0").to_string()
}

/// Die Drehachse, wie sie gerade eingestellt ist
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub on: bool,
    pub dia: f64,
}
impl Axis {
    pub fn load(st: &Settings) -> Axis {
        let r = crate::rpjob::rotary_load(st);
        Axis { on: r["on"] == json!(true), dia: crate::jobtext::js_number(r.get("diameter")) }
    }
}

/// Angaben und Hinweise unter dem Bild
pub fn notes(tx: &Texts, r: &Rod, ax: Axis) -> (Vec<String>, Vec<String>) {
    let big = r.d0.max(r.d1);
    let mut info = vec![tx.tv("twr.stock", &[("d", mm(big)), ("l", mm(r.len))])];
    let core = 2.0 * r.core();
    let mut line = tx.tv("twr.core", &[("d", mm(core))]);
    if r.turns > 0.0 {
        line += &format!(" · {}", tx.tv("twr.pitch", &[("p", mm(r.worked() / r.turns))]));
    }
    info.push(line);
    info.push(match r.groove_radius() {
        Some(g) => tx.tv("twr.ball", &[("d", mm(2.0 * g))]),
        None => tx.t("twr.sharp"),
    });
    let mut warn = vec![];
    if core < 5.0 || core < big * 0.35 {
        warn.push(tx.tv("twr.thin", &[("d", mm(core))]));
    }
    if r.len > 12.0 * core {
        warn.push(tx.t("twr.long"));
    }
    if r.end0 < 10.0 || r.end1 < 10.0 {
        warn.push(tx.t("twr.ends"));
    }
    if !ax.on {
        warn.push(tx.t("twr.axisOff"));
    } else if big > ax.dia + 1e-6 {
        warn.push(tx.tv("twr.axisSmall", &[("s", mm(ax.dia)), ("d", mm(big))]));
    }
    (info, warn)
}

pub enum Act {
    None,
    Close,
    Mill,
    Stl,
    /// Drehachse einschalten, Rundstab so dick wie der Stab
    Axis,
    /// den Rundstab erst aus einem Kantholz fräsen (roundwin.rs)
    Round,
}

pub struct TwistWin {
    pub r: Rod,
    view: MeshView,
    mesh: Option<(Rod, Vec<T>)>,
}

impl TwistWin {
    pub fn new(r: Rod) -> Self {
        TwistWin { r, view: MeshView::default(), mesh: None }
    }

    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        let r = &mut self.r;
        form::card(ui, tx, "shape");
        pick(ui, tx, "twr-shape", tx.t("twr.shape"), &mut r.shape, &SHAPES, "twr.shape.");
        let mut n = r.n.max(fewest(&r.shape)) as f64;
        let label = tx.t(match r.shape.as_str() {
            "rope" => "twr.n.rope",
            "poly" => "twr.n.poly",
            "star" => "twr.n.star",
            _ => "twr.n.groove",
        });
        if num(ui, label, &mut n, fewest(&r.shape) as f64, 32.0, 1.0, "") {
            r.n = n.round() as usize;
        }
        if r.shape != "poly" {
            num(ui, tx.t("twr.depth"), &mut r.depth, 5.0, 70.0, 1.0, "%");
        }
        if r.shape == "groove" {
            num(ui, tx.t("twr.width"), &mut r.width, 10.0, 95.0, 1.0, "%");
        }
        form::card_named(ui, tx.t("twr.sec.twist"), "rotateRight");
        num(ui, tx.t("twr.turns"), &mut r.turns, 0.0, 60.0, 0.25, "");
        pick(ui, tx, "twr-dir", tx.t("twr.dir"), &mut r.dir, &DIRS, "twr.dir.");
        form::card(ui, tx, "size");
        num(ui, tx.t("twr.len"), &mut r.len, 20.0, 3000.0, 1.0, "mm");
        let same = r.d0 == r.d1;
        if num(ui, tx.t("twr.d0"), &mut r.d0, 5.0, 400.0, 0.5, "mm") && same {
            // gleich dicke Stäbe bleiben gleich dick
            r.d1 = r.d0;
        }
        num(ui, tx.t("twr.d1"), &mut r.d1, 5.0, 400.0, 0.5, "mm");
        form::card_named(ui, tx.t("twr.sec.ends"), "circle");
        num(ui, tx.t("twr.end0"), &mut r.end0, 0.0, 1000.0, 1.0, "mm");
        num(ui, tx.t("twr.end1"), &mut r.end1, 0.0, 1000.0, 1.0, "mm");
        num(ui, tx.t("twr.run"), &mut r.run, 0.5, 500.0, 1.0, "mm");
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, ax: Axis, mat: &str) -> Act {
        let (mut act, mut open) = (Act::None, true);
        crate::gens::big_window(ctx, tx.t("twr.title"), "twistRod", &mut open, |ui, body_h| {
            crate::gens::two_sides(
                ui,
                "twistRod",
                body_h,
                Some(tx.t("twr.desc")),
                self,
                |w, ui| w.fields(ui, tx),
                |w, ui| {
                    let r = clamp(&w.r);
                    let (info, warn) = notes(tx, &r, ax);
                    let notes = stage::Notes::new(ui, &info, &warn, tx.t("twr.hint"));
                    let size = egui::vec2(ui.available_width(), notes.room(ui));
                    if w.mesh.as_ref().is_none_or(|m| m.0 != r) {
                        let tris = r.mesh(LOOK).chunks_exact(9).map(|t| std::array::from_fn(|i| std::array::from_fn(|k| t[3 * i + k] as f64))).collect();
                        w.mesh = Some((r.clone(), tris));
                    }
                    let big = r.d0.max(r.d1) / 2.0;
                    let look = crate::matlook::look(mat, 2, big, big, big, big);
                    if let Some((_, tris)) = &w.mesh {
                        w.view.ui(ui, size, &[Item { tris, color: [0.86, 0.71, 0.5], look }], &[]);
                    }
                    ui.add_space(10.0);
                    notes.show(ui);
                },
            );
            let (c, ok) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("twr.mill"), true, |ui| {
                if crate::pagelook::button(ui, &tx.t("twr.stl"), false, false, true).clicked() {
                    act = Act::Stl;
                }
                if crate::pagelook::button(ui, &tx.t("twr.round"), false, false, true).on_hover_text(tx.t("twr.roundTip")).clicked() {
                    act = Act::Round;
                }
                if !ax.on && crate::pagelook::button(ui, &tx.t("twr.axisOn"), false, false, true).on_hover_text(tx.t("twr.axisOnTip")).clicked() {
                    act = Act::Axis;
                }
            });
            if ok {
                act = Act::Mill;
            }
            if c {
                act = Act::Close;
            }
        });
        if !open || (matches!(act, Act::None) && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        act
    }
}

/// Werte im Fenster „3D-Fräsen“: rundum, Achse des Stabs, nichts skaliert
pub fn setup_cam(m: &mut crate::modelcam::MCam, r: &Rod) {
    m.set("rmode", json!("wrap"));
    m.set("raxis", json!(0));
    m.set("rlen", json!(crate::reliefcam::fix2(r.len)));
    // der Kern, den kein Fräser berührt, darf nicht dicker sein als der Stab an seiner dünnsten Stelle
    m.set("rcore", json!((CORE.min(2.0 * r.core()) * 10.0).floor() / 10.0));
}

impl App {
    pub(crate) fn twist_open(&mut self) {
        // an der Drehbank gibt es kein 3D-Fräsen
        if self.lathe_bed() {
            return self.log(self.tx.t("deco.onlyMill"));
        }
        self.ex.twist = Some(TwistWin::new(load(Settings::load().get(KEY).as_deref())));
    }

    /// nur für Bilder (pagelook.rs): „mill“ = gleich weiter zum 3D-Fräsen und rechnen
    pub(crate) fn look_twist(&mut self, what: &str) {
        self.twist_open();
        if what == "mill" {
            let Some(w) = self.ex.twist.take() else { return };
            let r = clamp(&w.r);
            self.open_rod_cam(self.tx.t("twr.title"), r.mesh(MILL), &r);
            self.look_cam3d_cut();
        }
    }

    pub(crate) fn twist_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.twist.take() else { return };
        let st = Settings::load();
        let act = w.ui(ctx, &self.tx, Axis::load(&st), &crate::modelwin::view_mat(&st));
        let r = clamp(&w.r);
        if !matches!(act, Act::None) {
            let mut own = crate::natstore::Store::load();
            own.set(KEY, stored(&r));
            let _ = own.save();
        }
        match act {
            Act::Close => return,
            Act::Mill => {
                return self.open_rod_cam(self.tx.t("twr.title"), r.mesh(MILL), &r);
            }
            Act::Stl => self.twist_stl(&r),
            Act::Axis => {
                let mut v = crate::rpjob::rotary_load(&st);
                let patch = json!({ "on": true, "shape": "round", "diameter": r.d0.max(r.d1) });
                crate::rpjob::rotary_set(&mut v, patch.as_object().expect("object"));
                crate::rpanel::store_keys(self, &[("cnc_craft_rotary", v.to_string())]);
            }
            Act::Round => {
                self.round_open(Some([r.d0.max(r.d1), r.len]));
                if self.ex.round.is_some() {
                    return;
                }
            }
            Act::None => {}
        }
        self.ex.twist = Some(w);
    }

    fn twist_stl(&mut self, r: &Rod) {
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("stl.saveTitle")).add_filter("STL", &["stl"]).set_file_name("twisted-rod.stl").save_file() else { return };
        let data = crate::stlexport::stl_bytes(&[(String::new(), r.mesh(MILL).iter().map(|v| *v as f64).collect())]);
        self.log(match std::fs::write(&p, &data) {
            Ok(()) => self.tx.tv("stl.saved", &[("n", ((data.len() - 84) / 50).to_string()), ("p", p.display().to_string())]),
            Err(e) => format!("{} {e}", self.tx.t("log.error")),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_stored_and_kept_in_their_limits() {
        let r = Rod { shape: "star".into(), n: 5, dir: "both".into(), turns: 3.25, ..defaults() };
        assert_eq!(load(Some(&stored(&r))), r);
        assert_eq!(load(Some("{")), defaults());
        let c = load(Some(r#"{"shape":"poly","n":1,"len":50,"end0":900,"end1":900,"turns":-3,"dir":"up","depth":"x"}"#));
        assert_eq!((c.n, c.end0, c.end1, c.turns, c.dir.as_str(), c.depth), (3, 40.0, 0.0, 0.0, "right", 35.0));
        assert!(c.worked() >= 10.0);
    }

    #[test]
    fn hints_fit_the_rod() {
        let tx = Texts::new("de");
        let on = Axis { on: true, dia: 40.0 };
        let (info, warn) = notes(&tx, &defaults(), on);
        assert!(info[0].contains("40 mm") && info[1].contains("26 mm") && info[1].contains("125 mm"), "{info:?}");
        assert_eq!(warn, Vec::<String>::new());
        let (_, warn) = notes(&tx, &defaults(), Axis { on: false, dia: 40.0 });
        assert_eq!(warn, [tx.t("twr.axisOff")]);
        let (_, warn) = notes(&tx, &Rod { depth: 70.0, len: 900.0, end0: 0.0, shape: "star".into(), ..defaults() }, Axis { on: true, dia: 30.0 });
        assert_eq!(warn.len(), 4, "{warn:?}");
        // jede Form hat ihre Texte
        for s in SHAPES {
            assert!(tx.has(&format!("twr.shape.{s}")), "{s}");
        }
    }

    /// der ganze Weg: Stab → Fenster „3D-Fräsen“ → rundum gerechnet. Die Bahn bleibt am Stab und kommt bis in die Täler
    #[test]
    fn the_rod_is_milled_around_the_axis() {
        let tools = vec![json!({ "id": "e6", "name": "Flat 6", "type": "endmill", "diameter": 6, "stepZ": 2 }), json!({ "id": "b4", "name": "Ball 4", "type": "ball", "diameter": 4, "stepZ": 1 })];
        let r = Rod { len: 80.0, d0: 30.0, d1: 30.0, shape: "flute".into(), n: 4, turns: 0.5, depth: 25.0, end0: 10.0, end1: 10.0, ..defaults() };
        let pos = r.mesh(30_000);
        let mut m = crate::modelcam::defaults(&pos, &tools, None);
        m.rot_on = true;
        setup_cam(&mut m, &r);
        assert_eq!((m.rot().as_str(), m.n("rlen"), m.n("rcore")), ("wrap", 80.0, 6.0));
        let (mesh, max_r, k) = crate::modelrot::mesh(&m);
        assert!((max_r - 15.0).abs() < 1e-3 && (k - 1.0).abs() < 1e-6, "{max_r} {k}");
        // Kugel Ø 4 in der Mitte: im Tal auf dem Grund, auf dem Steg am Umfang
        let st = Settings::from_map([("cnc_craft_rotary".to_string(), r#"{"on":true,"diameter":30}"#.to_string())].into_iter().collect());
        let rs = crate::modelrot::RotSet::load(&st, &Texts::new("en"));
        let (_, fin) = crate::modelrot::wrap_fields(&m, &tools, &rs);
        let f = fin.expect("finish");
        let v = |i: usize| mesh[i] as f64;
        let tris: Vec<crate::cam3d::Tri> = (0..mesh.len() / 9).map(|t| std::array::from_fn(|p| std::array::from_fn(|k| v(9 * t + 3 * p + k)))).collect();
        let h = crate::cam3d::rotary_field(&tris, &f.job().unwrap(), &std::sync::atomic::AtomicBool::new(false), &|_, _| {}).unwrap();
        let (nx, nt) = (f.nx as usize, f.nt as usize);
        let row: Vec<f64> = (0..nt).map(|j| h[j * nx + nx / 2] as f64).collect();
        let (lo, hi) = row.iter().fold((f64::MAX, f64::MIN), |b, v| (b.0.min(*v), b.1.max(*v)));
        assert!(hi <= 15.0 + 0.05 && hi > 14.8, "{hi}");
        assert!(lo >= 15.0 * 0.75 - 0.05 && lo < 15.0 * 0.75 + 0.3, "{lo}");
    }
}
