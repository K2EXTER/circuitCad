//! The loop gain of a switching supply, measured while it switches (AA4, `sim_core::fra`): the "ループゲイン" section with
//! "スイッチングしたまま測る" on, which it is by itself when the sheet has a DC-DC converter. The answer goes to the same viewer as the
//! small-signal loop gain (margins, Nyquist, Nichols). The step, the limit and the load are those of "電源の効率と損失".

use super::*;
use sim_core::fra::{cut_candidates, loop_gain_switching, FraSettings};
use sim_core::BreakDirection;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct FraUi {
    /// The switch as set by hand; None: on when there is a converter.
    pub(crate) on: Option<bool>,
    /// The lowest frequency; empty: from the switching frequency.
    pub(crate) fmin: String,
}

impl SchEditor {
    /// Whether the loop gain is measured on the switching circuit.
    pub(super) fn fra_on(&self) -> bool {
        self.fra.on.unwrap_or_else(|| sim_core::fra::has_switching_supply(&self.sch))
    }

    pub fn set_loop_step(&mut self, step: &str) {
        self.settle.tstep = step.into();
    }

    /// The run; on another thread when `background` (a few seconds to a minute).
    pub(super) fn run_fra(&mut self, background: bool) {
        self.settle.stop();
        let input = (|| {
            let c = self.sim_circuit().map_err(|e| e.join(" / "))?;
            // the upper resistor of the divider, when none was named (or the name is from another sheet)
            if !c.elements.iter().any(|e| e.name().eq_ignore_ascii_case(self.loop_part.trim())) {
                self.loop_part = cut_candidates(&c).into_iter().next().ok_or("信号を入れる抵抗が見つかりません。「切る部品」に、出力から帰還の点 (FB) へ行く抵抗 (分圧の上側) を入れてください")?;
            }
            let part = self.loop_part.trim().to_string();
            let dir = BreakDirection::from_net(&c, &part, &self.loop_from)?;
            let fmin = match self.fra.fmin.trim() {
                "" => None,
                t => Some(parse_value(t).filter(|v| *v > 0.0).ok_or("下の周波数を、0 より大きい数で入れてください (例: 1k)")?),
            };
            Ok::<_, String>((c, FraSettings { base: self.settle_settings()?, part, dir, fmin, ..Default::default() }))
        })();
        let watch = Arc::new(sim_core::TranWatch::default());
        self.settle.watch = Some(watch.clone());
        let compute = move || {
            let (c, s) = input?;
            loop_gain_switching(&c, &s, Some(watch)).map_err(|e| e.to_string())
        };
        self.run_job(background, "スイッチングしたままのループゲイン", compute, |s, r| {
            s.settle.watch = None;
            let (mut range, mut notes) = ((1e3, 1e5), vec![]);
            let outcome = r
                .map(|r| {
                    range = (r.freq[0], r.freq[r.freq.len() - 1]);
                    let how = if r.fsw > 0.0 { format!("{} のスイッチングのまま", eng(r.fsw, "Hz")) } else { "スイッチングしない回路".into() };
                    notes.push(format!("{how}、{} の {} 側に {} (実効値) の信号を入れて測りました", r.element, r.from_net, eng(r.signal, "V")));
                    let sig = sim_core::AcSignal { name: sim_core::LOOP_SIGNAL.into(), unit: "V", re: r.t.iter().map(|z| z.re).collect(), im: r.t.iter().map(|z| z.im).collect() };
                    AcResult { freq: r.freq, signals: vec![sig], warnings: r.warnings }
                })
                .map_err(|e| vec![e]);
            s.finish_loop(outcome, range, notes);
        });
    }

    /// The switch and its boxes, above the button of the section.
    pub(super) fn fra_boxes(&mut self, ui: &mut egui::Ui) {
        let mut on = self.fra_on();
        let tip = i18n::tr("DC-DC (スイッチング電源) は、止まった点のまわりの小信号の解析 (AC) では、ループを測れません。これを入れると、電源を実際に動かしたまま、帰還の線に小さい信号を入れて、周波数ごとのゲインと位相を測ります (実機の周波数特性分析器と同じ測り方)。DC-DC の部品がある回路では、はじめから入っています");
        if ui.checkbox(&mut on, i18n::tr("スイッチングしたまま測る")).on_hover_text(tip).changed() {
            self.fra.on = Some(on);
        }
        if !on {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(i18n::tr("刻み"));
            ui.add(egui::TextEdit::singleline(&mut self.settle.tstep).desired_width(44.0)).on_hover_text(i18n::tr("過渡解析の刻みの上限 (秒)。スイッチングの 1 周期の 1/50 くらい。「電源の効率と損失」の刻みと同じ欄です"));
            ui.label("s");
            ui.label(i18n::tr("下の周波数"));
            ui.add(egui::TextEdit::singleline(&mut self.fra.fmin).desired_width(44.0).hint_text(i18n::tr("自動"))).on_hover_text(i18n::tr("測るいちばん低い周波数。空欄なら、スイッチングの周波数の 1/200。下げるほど、計算が長くなります。上は、スイッチングの周波数の 0.45 倍までです"));
            ui.label("Hz");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_with_a_converter_measures_while_it_switches_and_says_what_is_missing() {
        let mut e = SchEditor::default();
        let open = |e: &mut SchEditor, n: &str| e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(n));
        open(&mut e, "loop_cap_load.schjson");
        assert!(!e.fra_on());
        open(&mut e, "supply_plan.schjson");
        assert!(e.fra_on());
        // the divider's upper resistor is found; a lower resistor is refused before anything is solved
        assert_eq!(cut_candidates(&e.sim_circuit().unwrap()), ["R2"]);
        e.loop_part = "R3".into();
        e.analyze_loop();
        assert!(e.ac.as_ref().unwrap().outcome.as_ref().unwrap_err()[0].contains("分圧の上側"));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| e.panel_loop(ui));
        out.textures_delta.clear();
    }
}
