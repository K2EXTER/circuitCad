//! "安全動作領域 (SOA) の点検" (AA3): the voltage and current of each transistor over the transient run, drawn on its data sheet's SOA graph,
//! with how much of the time allowed it uses (`sim_core::soa`).

use super::*;
use sim_core::RatingLevel;
use sim_core::soa::{soa_check, SoaPart, SoaReport, SOA_HINT};

#[derive(Default)]
pub(crate) struct SoaUi {
    /// The circuit the answer is for, and the answer.
    result: Option<(String, Result<SoaReport, String>)>,
    /// The part whose graph the viewer shows.
    sel: usize,
    pub(super) open: bool,
}

impl SoaUi {
    pub fn has_result(&self) -> bool {
        self.result.is_some()
    }
    /// The answer and the circuit it is for.
    pub(super) fn report(&self) -> Option<&Result<SoaReport, String>> {
        self.result.as_ref().map(|(_, r)| r)
    }
    pub fn has_curves(&self) -> bool {
        self.open && matches!(&self.result, Some((_, Ok(r))) if !r.parts.is_empty())
    }
}

fn level_color(l: Option<RatingLevel>) -> Color32 {
    match l {
        Some(RatingLevel::Over) => crate::theme::error(),
        Some(RatingLevel::Caution) => crate::theme::warn(),
        None => crate::theme::ok(),
    }
}

/// "100 µs" for a line of the graph.
pub(super) fn line_name(t: f64) -> String {
    if t == 0.0 { "DC".into() } else { eng(t, "s").replace(".000", "").replace("0.00 ", "0 ").replace("00.0 ", "00 ").replace(".00 ", " ") }
}

impl SchEditor {
    /// Checks the last transient run; runs it first when there is none, or the circuit has changed.
    pub fn run_soa(&mut self) {
        if self.tran.as_ref().is_none_or(|t| t.signature != self.signature()) {
            self.run_tran();
        }
        let sch = self.with_library_ratings();
        let fail = |e: &[String]| Err(format!("過渡解析が失敗しました: {}", e.first().cloned().unwrap_or_default()));
        let result = match (&self.tran, self.sim_circuit()) {
            (Some(TranView { outcome: Ok(tr), .. }), Ok(c)) => Ok(soa_check(&sch, &c, tr, self.sim_temp().unwrap_or(T_NOM_C))),
            (Some(TranView { outcome: Err(e), .. }), _) => fail(e),
            (_, Err(e)) => fail(&e),
            _ => Err("過渡解析の終了時間を入れてください".into()),
        };
        self.status = match &result {
            Ok(r) => match r.parts.first() {
                Some(p) => p.message(),
                None if r.without.is_empty() => "安全動作領域の点検: トランジスタがありません".into(),
                None => "安全動作領域の点検: 図のデータを持つトランジスタがありません".into(),
            },
            Err(e) => format!("安全動作領域を点検できませんでした: {e}"),
        };
        self.soa.sel = 0;
        self.soa.open = matches!(&result, Ok(r) if !r.parts.is_empty());
        if self.soa.open {
            self.wave_mode = WaveMode::Soa;
        }
        self.soa.result = Some((self.signature(), result));
        self.mark_made("soa");
    }

    pub(super) fn panel_soa(&mut self, ui: &mut egui::Ui) {
        let mut run = false;
        ui.horizontal(|ui| {
            run = ui
                .button(i18n::tr("点検する"))
                .on_hover_text(i18n::tr("過渡解析の波形 (無ければ先に回します) で、トランジスタごとに、かかる電圧と流れる電流を、データシートの安全動作領域の図に重ねます"))
                .clicked();
            crate::icons::help(ui, "トランジスタは、電圧と電流が別々には定格の中でも、同時に大きいと壊れます。安全動作領域 (SOA) の図は、縦が電流、横が電圧で、線ごとに「この長さのパルスなら、ここまで」を表します。電圧が高いほど、熱だけで決まるより早く壊れます (電流が 1 か所に集まるため)。スイッチの切り替わりのように一瞬なら通れて、ゆっくり動かすと壊れる場所があります。「使った割合」は、その場所で許される時間のうち、実際にいた時間の割合です。100% を超えたら図の外です。短い休みをはさんだくり返しの平均の温度は、過渡解析の「接合部の温度」で見てください");
        });
        if run {
            self.run_soa();
        }
        let Some((sig, result)) = &self.soa.result else { return };
        let r = match result {
            Ok(r) => r,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        if *sig != self.signature() {
            ui.label(egui::RichText::new(i18n::tr("点検したあとで回路が変わりました")).small().color(crate::theme::warn()));
        }
        let mut pick = None;
        if !r.parts.is_empty() {
            egui::Grid::new("soa_grid").num_columns(4).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                for (h, tip) in [("部品", "押すと、図を出します"), ("使った割合", "許される時間のうち、図の DC の線の外にいた時間の割合。100% を超えると、壊れるおそれがあります"), ("いちばん厳しい所", "その瞬間の電圧と電流"), ("いた時間", "DC の線の外にいた、ひと続きの時間")] {
                    ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong()).on_hover_text(i18n::tr_dyn(tip));
                }
                ui.end_row();
                for (k, p) in r.parts.iter().enumerate() {
                    if ui.selectable_label(self.soa.open && self.soa.sel == k, &p.refdes).clicked() {
                        pick = Some(k);
                    }
                    let mark = if p.level() == Some(RatingLevel::Over) { "× " } else { "" };
                    ui.label(egui::RichText::new(format!("{mark}{:.0} %", 100.0 * p.used())).color(level_color(p.level()))).on_hover_text(i18n::tr_dyn(&p.message()));
                    match p.worst {
                        Some(w) => {
                            ui.label(format!("{} {}", eng(w.v, "V"), eng(w.i, "A")));
                            ui.label(sim_core::format_time(w.to - w.from));
                        }
                        None => {
                            ui.label("—");
                            ui.label("—");
                        }
                    }
                    ui.end_row();
                }
            });
        }
        if let Some(p) = r.parts.iter().find(|p| p.level().is_some()) {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(i18n::tr_dyn(&p.message())).small().color(level_color(p.level())));
                crate::icons::help(ui, SOA_HINT);
            });
        }
        if !r.without.is_empty() {
            ui.label(egui::RichText::new(i18n::trf!("図のデータが無い部品: {}", r.without.join("、"))).small().weak())
                .on_hover_text(i18n::tr("部品の編集の「データシートの情報」の「安全動作領域 (SOA)」に、データシートの図の線を入れると点検できます。無い部品も、熱だけは過渡解析の指摘で見ています"));
        }
        if let Some(k) = pick {
            self.soa.sel = k;
            self.soa.open = true;
            self.wave_mode = WaveMode::Soa;
        }
    }

    pub(super) fn soa_wave_panel(&mut self, ui: &mut egui::Ui) {
        let Some((_, Ok(r))) = &self.soa.result else { return };
        let Some(p) = r.parts.get(self.soa.sel) else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            crate::widgets::heading_inline(ui, i18n::trf!("{} の安全動作領域", p.refdes)).on_hover_text(p.rating.from.as_str());
            if crate::widgets::close_x(ui, "安全動作領域の図") {
                close = true;
            }
            plot::help_button(ui);
            ui.label(egui::RichText::new(i18n::trf!("使った割合 {:.0} %", 100.0 * p.used())).color(level_color(p.level())));
            if p.dc_from_power {
                ui.small(i18n::tr("DC の線は定格の電力から")).on_hover_text(i18n::tr("データシートの図に DC の線が無いので、いちばん長いパルスの線を、定格の電力まで下げて使っています"));
            }
            ui.small(i18n::tr("色の線 = その長さのパルスで許される所 (データシート) / 白 = 計算した動き / ○ = いちばん厳しい瞬間"));
        });
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        draw(ui, rect, p, resp.hover_pos());
        if close {
            self.soa.open = false;
        }
    }
}

/// The range that holds `x`, in whole decades (log10).
fn decades(x: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) = x.filter(|v| *v > 0.0).map(f64::log10).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
    if lo > hi { (0.0, 1.0) } else { (lo.floor(), hi.ceil().max(lo.floor() + 1.0)) }
}

fn draw(ui: &mut egui::Ui, rect: egui::Rect, p: &SoaPart, hover: Option<Pos2>) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(18, 22, 18));
    let area = egui::Rect::from_min_max(rect.min + Vec2::new(56.0, 8.0), rect.max - Vec2::new(70.0, 24.0));
    if area.width() < 40.0 || area.height() < 40.0 {
        return;
    }
    let points = || p.rating.curves.iter().flat_map(|c| &c.points);
    let (x0, x1) = decades(points().map(|q| q[0]));
    let (y0, y1) = decades(points().map(|q| q[1]).chain(p.worst.map(|w| w.i)));
    let at = |v: f64, i: f64| {
        let f = |x: f64, a: f64, b: f64| ((x.max(1e-12).log10() - a) / (b - a)) as f32;
        Pos2::new(area.left() + f(v, x0, x1) * area.width(), area.bottom() - f(i, y0, y1) * area.height())
    };
    let font = egui::FontId::proportional(11.0);
    let (grid, fine, text) = (Color32::from_gray(70), Color32::from_gray(38), Color32::from_gray(170));
    for (lo, hi, vertical) in [(x0, x1, true), (y0, y1, false)] {
        for d in lo as i32..=hi as i32 {
            for m in 1..10 {
                let x = m as f64 * 10f64.powi(d);
                if x > 1.0001 * 10f64.powf(hi) {
                    break;
                }
                let stroke = Stroke::new(1.0, if m == 1 { grid } else { fine });
                if vertical {
                    let q = at(x, 10f64.powf(y0)).x;
                    painter.line_segment([Pos2::new(q, area.top()), Pos2::new(q, area.bottom())], stroke);
                    if m == 1 {
                        painter.text(Pos2::new(q, area.bottom() + 4.0), egui::Align2::CENTER_TOP, format!("{}V", format_value(x)), font.clone(), text);
                    }
                } else {
                    let q = at(10f64.powf(x0), x).y;
                    painter.line_segment([Pos2::new(area.left(), q), Pos2::new(area.right(), q)], stroke);
                    if m == 1 {
                        painter.text(Pos2::new(area.left() - 4.0, q), egui::Align2::RIGHT_CENTER, format!("{}A", format_value(x)), font.clone(), text);
                    }
                }
            }
        }
    }
    let inner = painter.with_clip_rect(area);
    // the data sheet's lines, at the temperature of the run
    let mut label_y = f32::MIN;
    for (k, c) in p.rating.curves.iter().enumerate() {
        let color = plot::series(k);
        let Some(first) = c.points.first() else { continue };
        // up to the corner along the ceiling or the same power, then the points
        let from = 10f64.powf(x0).min(first[0]);
        let mut volts: Vec<f64> = (0..40).map(|n| from * (first[0] / from).powf(n as f64 / 40.0)).collect();
        volts.extend(c.points.iter().map(|q| q[0]));
        let line: Vec<Pos2> = volts.iter().map(|v| at(*v, p.derate * p.rating.amps(c, *v))).collect();
        let end = line[line.len() - 1];
        inner.add(egui::Shape::line(line, Stroke::new(1.5, color)));
        inner.line_segment([end, Pos2::new(end.x, area.bottom())], Stroke::new(1.0, Color32::from_gray(110)));
        // the names one below the other at the right
        label_y = (label_y + 13.0).max(end.y.clamp(area.top(), area.bottom()));
        painter.text(Pos2::new(end.x + 6.0, label_y), egui::Align2::LEFT_CENTER, line_name(c.t), font.clone(), color);
    }
    // what the part does; a point with no current is below the graph
    let path: Vec<Pos2> = p.path.iter().map(|q| at(q[0], q[1])).collect();
    inner.add(egui::Shape::line(path, Stroke::new(1.2, Color32::from_gray(235))));
    if let Some(w) = p.worst {
        inner.circle_stroke(at(w.v, w.i), 5.0, Stroke::new(2.0, level_color(p.level())));
    }
    if let Some(h) = hover.filter(|h| area.contains(*h)) {
        let f = |t: f32, a: f64, b: f64| 10f64.powf(a + t as f64 * (b - a));
        let (v, i) = (f((h.x - area.left()) / area.width(), x0, x1), f((area.bottom() - h.y) / area.height(), y0, y1));
        let t = p.rating.allowed(v, i, p.derate);
        let allowed = if t.is_infinite() { i18n::tr("ずっと居られます").to_string() } else { i18n::trf!("{} まで", sim_core::format_time(t)) };
        painter.text(area.left_top() + Vec2::new(8.0, 4.0), egui::Align2::LEFT_TOP, format!("{} {}: {allowed}", eng(v, "V"), eng(i, "A")), egui::FontId::proportional(13.0), Color32::from_gray(230));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slow_switch_of_the_sample_leaves_the_area_and_is_drawn() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/soa_slow_switch.schjson"));
        e.run_soa();
        let r = e.soa.result.as_ref().unwrap().1.as_ref().unwrap();
        // the same load on two gates: the one held half on for milliseconds is out, the quick one is not
        let used = |n: &str| r.parts.iter().find(|p| p.refdes == n).unwrap().used();
        assert!(used("Q1") > 1.0 && used("Q2") < 0.5, "{} {}", used("Q1"), used("Q2"));
        assert!(e.has_wave() && e.status.contains("Q1"), "{}", e.status);
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            e.panel_soa(ui);
            e.soa_wave_panel(ui);
        });
        out.textures_delta.clear();
        assert_eq!((line_name(0.0), line_name(1e-4), line_name(1e-2)), ("DC".into(), "100 µs".into(), "10 ms".into()));
    }
}
