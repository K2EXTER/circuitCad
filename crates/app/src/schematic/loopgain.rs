//! Loop gain of a feedback circuit by injection. The result is shown in the AC viewer (Bode plot, crossover cursors, margins), as a
//! signal "T".

use super::*;
use crate::plot::xy::{self, Line, XyCurve, XyMark, XyStyle, XyView};
use sim_core::{loop_gain, nyquist_squeeze, stability_marks, AcSignal, BreakDirection, C64};

/// How the loop gain is drawn: the Bode plot (gain and phase over frequency), or the same curve as one line in the plane.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum LoopChart {
    #[default]
    Bode,
    /// Re T against Im T, with -1 (the closed loop 1 + T is zero there).
    Nyquist,
    /// Phase against gain in dB, with (-180°, 0 dB).
    Nichols,
}

impl LoopChart {
    pub(super) const ALL: [(LoopChart, &'static str, &'static str); 3] = [
        (LoopChart::Bode, "ボード線図", "ゲインと位相を、周波数を横軸に 2 段で描きます"),
        (
            LoopChart::Nyquist,
            "ナイキスト線図",
            "ループゲイン T を、周波数を変えながら複素数の平面に 1 本の線で描きます。線が -1 の点 (赤い ×) の右を通れば安定で、-1 から離れているほど余裕があります。単位円との交点が位相余裕、負の実軸との交点がゲイン余裕です",
        ),
        (
            LoopChart::Nichols,
            "ニコルス線図",
            "横軸を位相、縦軸をゲイン (dB) にして T を 1 本の線で描きます。(-180°, 0 dB) の点 (赤い ×) の右下を通れば安定です。0 dB の線との交点から -180° までの横の距離が位相余裕、-180° の線との交点から 0 dB までの縦の距離がゲイン余裕です",
        ),
    ];
}

const RED: Color32 = Color32::from_rgb(255, 110, 100);
const GREEN: Color32 = Color32::from_rgb(110, 210, 130);
const AMBER: Color32 = Color32::from_rgb(240, 190, 80);

/// The marks shared by the two charts, as (point on the chart, label) pairs: the gain crossover, the phase crossover, the point
/// nearest to -1. `place` turns a T into a point of the chart.
fn margin_marks(freq: &[f64], t: &[C64], place: &dyn Fn(f64, C64) -> (f64, f64), nearest: bool) -> Vec<XyMark> {
    let m = stability_marks(freq, t);
    let mut out = vec![];
    if let Some((f, tg)) = m.gain_cross {
        let pm = 180.0 + tg.arg_deg();
        let pm = if pm > 180.0 { pm - 360.0 } else { pm };
        out.push(XyMark { at: place(f, tg), color: if pm >= 45.0 { GREEN } else { AMBER }, shape: xy::Shape::Dot, inline: false, text: format!("位相余裕 {pm:.0}° ({})", eng(f, "Hz")) });
    }
    if let Some((f, tp)) = m.phase_cross {
        let gm = -20.0 * tp.abs().max(1e-15).log10();
        out.push(XyMark { at: place(f, tp), color: if gm >= 6.0 { GREEN } else { AMBER }, shape: xy::Shape::Square, inline: false, text: format!("ゲイン余裕 {gm:.1} dB ({})", eng(f, "Hz")) });
    }
    if nearest && let Some((f, tn, d)) = m.nearest {
        out.push(XyMark { at: place(f, tn), color: Color32::from_gray(220), shape: xy::Shape::Ring, inline: false, text: format!("-1 に最も近い所: 距離 {d:.2} ({})", eng(f, "Hz")) });
    }
    out
}

/// Draws the loop gain `t` as a Nyquist or Nichols chart in `rect`.
pub(super) fn draw_loop_chart(ui: &mut egui::Ui, rect: Rect, freq: &[f64], t: &[C64], chart: LoopChart, squeeze: bool, view: &mut XyView) {
    let tags = freq;
    match chart {
        LoopChart::Bode => {}
        LoopChart::Nyquist => {
            let map = |z: C64| if squeeze { nyquist_squeeze(z) } else { z };
            let pts: Vec<(f64, f64)> = t.iter().map(|z| map(*z)).map(|z| (z.re, z.im)).collect();
            // the negative frequencies are the mirror image; together they close the curve the criterion counts round -1
            let mirror: Vec<(f64, f64)> = pts.iter().map(|p| (p.0, -p.1)).collect();
            let circle: Vec<(f64, f64)> = (0..=96).map(|k| k as f64 / 96.0 * std::f64::consts::TAU).map(|a| (a.cos(), a.sin())).collect();
            let curves = [
                XyCurve { name: "単位円 |T| = 1", color: Color32::from_gray(110), pts: &circle, tags: &[], line: Line::Dashed },
                XyCurve { name: "T (負の周波数)", color: plot::ghost_color(crate::plot::series(0)), pts: &mirror, tags: &[], line: Line::Dashed },
                XyCurve { name: "T", color: crate::plot::series(0), pts: &pts, tags, line: Line::Solid },
            ];
            let mut marks = vec![XyMark { at: (-1.0, 0.0), color: RED, shape: xy::Shape::Cross, text: "-1".into(), inline: true }];
            marks.extend(margin_marks(freq, t, &|_, z| { let z = map(z); (z.re, z.im) }, true));
            // the plain chart opens around -1 (a loop gain of 10^5 would make it a dot); the squeezed one shows everything
            let fit = (!squeeze).then_some(((-2.2, 1.4), (-1.8, 1.8)));
            let style = XyStyle { x_name: "実部 Re T", y_name: "虚部 Im T", x_unit: "", y_unit: "", plain: true, tag_name: "f", tag_unit: "Hz", shade_right: false };
            xy::draw_xy(ui, rect, egui::Id::new("loop_nyquist"), view, &curves, &marks, fit, &style);
        }
        LoopChart::Nichols => {
            let db: Vec<f64> = t.iter().map(|z| 20.0 * z.abs().max(1e-15).log10()).collect();
            let ph = continuous_phase(t);
            let pts: Vec<(f64, f64)> = ph.iter().copied().zip(db.iter().copied()).collect();
            let (plo, phi) = ph.iter().fold((-180.0f64, 0.0f64), |a, p| (a.0.min(*p), a.1.max(*p)));
            let (dlo, dhi) = db.iter().fold((0.0f64, 0.0f64), |a, d| (a.0.min(*d), a.1.max(*d)));
            let vline = [(-180.0, dlo - 10.0), (-180.0, dhi + 10.0)];
            let hline = [(plo - 30.0, 0.0), (phi + 30.0, 0.0)];
            let curves = [
                XyCurve { name: "-180°", color: Color32::from_gray(110), pts: &vline, tags: &[], line: Line::Dashed },
                XyCurve { name: "0 dB", color: Color32::from_gray(110), pts: &hline, tags: &[], line: Line::Dashed },
                XyCurve { name: "T", color: crate::plot::series(0), pts: &pts, tags, line: Line::Solid },
            ];
            let mut marks = vec![XyMark { at: (-180.0, 0.0), color: RED, shape: xy::Shape::Cross, text: "(-180°, 0 dB)".into(), inline: true }];
            // the phase on this chart is the continuous one, so a crossover point is put at the phase of the curve there
            let at_phase = |f: f64| {
                let k = freq.partition_point(|x| *x < f).clamp(1, freq.len() - 1);
                let a = ((f / freq[k - 1]).ln() / (freq[k] / freq[k - 1]).ln()).clamp(0.0, 1.0);
                ph[k - 1] * (1.0 - a) + ph[k] * a
            };
            marks.extend(margin_marks(freq, t, &|f, z| (at_phase(f), 20.0 * z.abs().max(1e-15).log10()), false));
            let fit = ((plo.min(-200.0), phi.max(0.0)), (dlo.max(-80.0), dhi.max(10.0)));
            let style = XyStyle { x_name: "位相 (°)", y_name: "ゲイン (dB)", x_unit: "°", y_unit: "", plain: true, tag_name: "f", tag_unit: "Hz", shade_right: false };
            xy::draw_xy(ui, rect, egui::Id::new("loop_nichols"), view, &curves, &marks, Some(fit), &style);
        }
    }
}

/// Phase in degrees, continuous along the sweep and starting in (-180, 180] (the Bode plot's phase).
fn continuous_phase(t: &[C64]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(t.len());
    for z in t {
        let mut p = z.arg_deg();
        if let Some(&prev) = out.last() {
            while p - prev > 180.0 {
                p -= 360.0;
            }
            while p - prev < -180.0 {
                p += 360.0;
            }
        }
        out.push(p);
    }
    out
}

impl SchEditor {
    /// Draw the loop gain as `kind` ("nyquist", "nichols", else the Bode plot); `plain` leaves the Nyquist chart unsqueezed.
    pub fn set_loop_chart(&mut self, kind: &str, plain: bool) {
        self.loop_chart = match kind {
            "nyquist" => LoopChart::Nyquist,
            "nichols" => LoopChart::Nichols,
            _ => LoopChart::Bode,
        };
        self.loop_squeeze = !plain;
        self.loop_xy = XyView::new(self.loop_chart == LoopChart::Nyquist);
    }

    /// The chart buttons over a loop gain result (Bode / Nyquist / Nichols) and the squeeze switch of the Nyquist chart.
    pub(super) fn loop_chart_buttons(chart: &mut LoopChart, squeeze: &mut bool, view: &mut XyView, ui: &mut egui::Ui) {
        for (c, name, hover) in LoopChart::ALL {
            if ui.selectable_label(*chart == c, i18n::tr(name)).on_hover_text(i18n::tr(hover)).clicked() && *chart != c {
                *chart = c;
                *view = XyView::new(c == LoopChart::Nyquist);
            }
        }
        if *chart == LoopChart::Nyquist && ui.checkbox(squeeze, i18n::tr("大きい所を縮める")).on_hover_text(i18n::tr("|T| が 1 より大きい所を、1 + log10|T| の距離に縮めて描きます (向きはそのまま)。低い周波数のループゲインは何万倍にもなり、そのままでは -1 の近くが点のようになるためです。単位円の内側と -1 の点、余裕の印の位置は変わりません。オフにすると、ふつうの目盛りで -1 の近くを描きます (ホイールで縮小して全体)")).changed() {
            view.auto = true;
        }
    }
}

/// A note for a loop that has the bundled op-amp models in it: most are one-pole amplifiers (a gain, one pole, an output
/// resistor), so the phase margin they give is larger than a real part's, which has a second pole. None without such a model.
/// The models are told by the first stage inside a part: `Bgm` (the data sheet models of 2026-11, `U1.Bgm`) or `Eop` (the
/// older models, still in saved circuits and the samples, `U1.Eop`).
pub(super) fn opamp_model_note(c: &sim_core::Circuit) -> Option<String> {
    let mut parts: Vec<String> = c
        .elements
        .iter()
        .filter_map(|e| match e {
            sim_core::Element::Vcvs { name, .. } => name.strip_suffix(".Eop").map(str::to_string),
            sim_core::Element::BSource { name, .. } => name.strip_suffix(".Bgm").map(str::to_string),
            _ => None,
        })
        .collect();
    parts.sort();
    parts.dedup();
    if parts.is_empty() {
        return None;
    }
    Some(format!(
        "注意: このループには、オペアンプのモデル ({}) があります。同梱のモデルは「増幅 → 極 → 出力抵抗」の簡単な形です。データシートに位相余裕が書かれている部品 (TL072) は第2の極でその値に合わせてありますが、ほかは第2の極を持たず、位相余裕が実物より大きく出ます (負荷の容量による分は表れます)。実機の余裕は、メーカーのモデルか、実機で確かめてください",
        parts.join("、")
    ))
}

impl SchEditor {
    pub fn set_loop_settings(&mut self, part: &str, from: &str) {
        self.loop_part = part.into();
        self.loop_from = from.into();
    }

    pub fn analyze_loop(&mut self) {
        self.last_run = LastRun::Loop;
        if self.fra_on() { self.run_fra(false) } else { self.run_loop() }
    }

    /// A click while choosing: the body of a part = the part to cut, a pin or wire = the net on its output side.
    pub(super) fn pick_loop(&mut self, g: (f32, f32), pt: Pt) {
        if let Some(i) = self.comp_at(g).filter(|i| !self.sch.components[*i].kind.is_power_symbol()) {
            self.loop_part = self.sch.components[i].refdes.clone();
            self.noise_pick = false;
            self.loop_pick = false;
            self.run_loop();
        } else if let Some(name) = net_at(&self.sch, pt) {
            self.loop_from = name;
            self.status = format!("出力側のネットを {} にしました。切る部品の本体をクリックしてください", self.loop_from);
        } else {
            self.status = "部品の本体 (切る部品) か、ピン・配線 (出力側のネット) をクリックしてください".into();
        }
    }

    pub(super) fn run_loop(&mut self) {
        if self.fra_on() {
            return self.run_fra(true);
        }
        let (Some(f0), Some(f1), Some(ppd)) = (parse_value(&self.ac_fstart), parse_value(&self.ac_fstop), parse_value(&self.ac_ppd)) else {
            self.status = "開始・終了周波数と点数/デケードを数値で入力してください (例: 10, 1Meg, 20)".into();
            return;
        };
        let part = self.loop_part.trim().to_string();
        let from = self.loop_from.trim().to_string();
        let outcome = if part.is_empty() {
            Err(vec!["ループを切る部品の名前を入力してください (帰還の抵抗が一番かんたんです。「回路図で選ぶ」でも入れられます)".to_string()])
        } else {
            match self.room_circuit() {
                Err(errs) => Err(errs.iter().map(|e| e.to_string()).collect()),
                Ok(c) => {
                    // the net on the output side picks the direction; without it both are tried
                    let dir = if from.is_empty() {
                        BreakDirection::Auto
                    } else {
                        let ends = c.elements.iter().find(|e| e.name().eq_ignore_ascii_case(&part)).and_then(|e| match e {
                            sim_core::Element::Resistor { a, b, .. } | sim_core::Element::Capacitor { a, b, .. } | sim_core::Element::Inductor { a, b, .. } => Some((*a, *b)),
                            _ => None,
                        });
                        match ends {
                            Some((a, _)) if c.names[a].eq_ignore_ascii_case(&from) => BreakDirection::AToB,
                            Some((_, b)) if c.names[b].eq_ignore_ascii_case(&from) => BreakDirection::BToA,
                            _ => BreakDirection::Auto,
                        }
                    };
                    loop_gain(&c, &part, dir, &AcSettings { fstart: f0, fstop: f1, sweep: AcSweep::Decade(ppd.max(0.0) as usize) })
                        .map(|r| {
                            let sig = |name: &str, v: &[sim_core::C64]| AcSignal { name: name.into(), unit: "V", re: v.iter().map(|z| z.re).collect(), im: v.iter().map(|z| z.im).collect() };
                            let mut warnings = r.warnings.clone();
                            warnings.insert(0, format!("{} の所でループを切りました (信号は {} → {} の向き)", r.element, r.from_net, r.to_net));
                            warnings.extend(opamp_model_note(&c));
                            AcResult { freq: r.freq.clone(), signals: vec![sig("T ループゲイン", &r.t), sig("Tv 電圧注入だけ", &r.tv), sig("Ti 電流注入だけ", &r.ti)], warnings }
                        })
                        .map_err(|e| vec![e.to_string()])
                }
            }
        };
        self.finish_loop(outcome, (f0, f1), vec![]);
    }

    /// Shows a loop gain (or why there is none) over `f0..f1` in the AC viewer.
    pub(super) fn finish_loop(&mut self, outcome: Result<AcResult, Vec<String>>, (f0, f1): (f64, f64), mut notes: Vec<String>) {
        let part = self.loop_part.trim().to_string();
        let mut selected = BTreeSet::new();
        selected.insert("T ループゲイン".to_string());
        // a loop gain that never reaches 1 means the cut is not in the loop: the curves are then meaningless (-300 dB, a phase that
        // wanders to 2000°), so it is said on top in the warning colour, not folded away among the other notes
        let mut outcome = outcome;
        if let Ok(r) = &mut outcome {
            let peak = r.signal("T ループゲイン").map_or(0.0, |t| t.mag().iter().copied().filter(|v| v.is_finite()).fold(0.0, f64::max));
            // (a measurement on the switching circuit says it itself: its range starts higher)
            if peak < 1.0 && !self.fra_on() {
                r.warnings.retain(|w| !w.starts_with("ループゲインが 1 を超えません"));
                notes.push(if peak < 1e-5 {
                    format!("▲ {} はループの途中にありません (ループゲインがほぼ 0)。グラフの値は使えません。帰還の抵抗など、出力から入力へ戻る道にある部品を切ってください", part)
                } else {
                    "▲ ループゲインが 1 を超えません。切った部品がループの途中にないか、向きが逆かもしれません (出力側のネットを指定して試してください)".to_string()
                });
            }
        }
        self.status = match &outcome {
            Ok(_) if notes.iter().any(|n| n.contains("ループの途中にありません")) => format!("ループゲイン: {} はループの途中にありません", part),
            Ok(r) => {
                let t = r.signal("T ループゲイン").expect("T");
                match sim_core::loop_margins(&r.freq, &t.db(), &t.phase_deg()).filter(|m| m.gain_crossover.is_some()) {
                    Some(m) => format!("ループゲイン: 0 dB の周波数 {}、位相余裕 {:.0}°", eng(m.gain_crossover.unwrap_or(0.0), "Hz"), m.phase_margin.unwrap_or(0.0)),
                    None => "ループゲイン: 計算範囲に 0 dB の交点がありません (周波数の範囲を変えてみてください)".to_string(),
                }
            }
            Err(e) => format!("ループゲインに失敗: {}", e.first().cloned().unwrap_or_default()),
        };
        let (lo, hi) = if f1 > f0 * 1.0001 { (f0, f1) } else { (f0 / 2.0, f0 * 2.0) };
        let ghost = self.ac.as_ref().and_then(|v| v.ghost.clone());
        self.show_ac(AcView { outcome, selected, plot: PlotState::log(lo.max(1e-30), hi), ghost, signature: self.signature(), loop_run: true, pz_run: false, psrr_run: false, cmrr_run: false, notes });
        self.mark_made("ac");
        self.wave_mode = WaveMode::Ac;
    }

    pub(super) fn panel_loop(&mut self, ui: &mut egui::Ui) {
        self.fra_boxes(ui);
        ui.horizontal(|ui| {
            ui.label(i18n::tr("切る部品"));
            ui.add(egui::TextEdit::singleline(&mut self.loop_part).desired_width(44.0).hint_text("R1"))
                .on_hover_text(i18n::tr("帰還のループの途中にある抵抗・コンデンサ・コイルの番号。ここでループを1か所切って、1周したときのゲインを測ります。帰還の抵抗 (出力からマイナス入力につながる抵抗) が一番かんたんです"));
            ui.label(i18n::tr("出力側"));
            ui.add(egui::TextEdit::singleline(&mut self.loop_from).desired_width(50.0).hint_text(i18n::tr("自動")))
                .on_hover_text(i18n::tr("切った部品の、出力に近いほうのネットの名前。空欄なら、両方の向きを試して、ゲインが大きいほうを使います"));
        });
        ui.horizontal(|ui| {
            if crate::widgets::pick_button(ui, self.loop_pick).on_hover_text(i18n::tr("押してから、部品の本体をクリックすると切る部品になり、すぐ解析します。ピンや配線をクリックすると、出力側のネットになります")).clicked() {
                self.loop_pick = !self.loop_pick;
                self.noise_pick = self.loop_pick;
                self.z_pick = false;
                self.pz_pick = false;
                self.pick_probe = false;
                self.supply_noise.pick = false;
                self.pick_hover = None;
                if self.loop_pick {
                    self.status = "回路図の、切りたい部品の本体をクリックしてください".into();
                }
            }
            if self.lit(ui.button(i18n::tr("ループゲインを実行")), "ループゲインを実行").on_hover_text(i18n::tr("帰還ループを切って、電圧と電流の試験信号を1回ずつ入れ、1周したときのゲイン (一巡伝達関数) を求めます。0 dB を横切る所の位相余裕で、安定かどうかが分かります。結果は AC解析と同じボード線図に出ます。周波数範囲・点数は AC解析の欄を共用します")).clicked() {
                self.last_run = LastRun::Loop;
                self.run_loop();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{Circuit, Element};

    fn example(name: &str) -> Circuit {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
        let s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join(name)).unwrap()).unwrap();
        sim_core::from_schematic(&s).unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    #[test]
    fn only_a_loop_with_an_op_amp_model_gets_the_note() {
        let mut c = Circuit::new();
        let (a, b) = (c.node("A"), c.node("B"));
        // a gain source that is not the first stage of a model, and one that is, in two parts
        c.elements.push(Element::Vcvs { name: "E1".into(), p: a, n: 0, cp: b, cn: 0, gain: 2.0 });
        assert!(opamp_model_note(&c).is_none());
        c.elements.push(Element::Vcvs { name: "U2.Eop".into(), p: a, n: 0, cp: b, cn: 0, gain: 1e5 });
        c.elements.push(Element::Vcvs { name: "U1.Eop".into(), p: a, n: 0, cp: b, cn: 0, gain: 1e5 });
        let note = opamp_model_note(&c).expect("a note");
        assert!(note.contains("U1、U2") && note.contains("第2の極") && !note.contains("E1"), "{note}");
    }

    #[test]
    fn the_examples_with_an_op_amp_get_the_note_and_the_passive_ones_do_not() {
        assert!(opamp_model_note(&example("opamp_loop_gain.schjson")).is_some_and(|n| n.contains("U1")));
        assert!(opamp_model_note(&example("rc_lowpass.schjson")).is_none());
        assert!(opamp_model_note(&example("rlc_poles.schjson")).is_none());
    }
}
