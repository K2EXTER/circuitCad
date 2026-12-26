//! "汚れの漏れの点検": how small a leak (dirt, moisture, insects) between a high-voltage net and a transistor's gate or base breaks the
//! circuit (`sim_core::leakage`). The left panel holds the run's length, the button and one row per place, weakest first.

use super::*;
use sim_core::leakage::{leak_check, LeakReport, LeakSettings};

pub(crate) struct LeakUi {
    pub(crate) tstop: String,
    pub(crate) view: Option<Result<LeakReport, String>>,
    /// "基板で確かめる" was pressed: the App opens the board's leak map (`pcb_core::surfleak`).
    pub(crate) to_board: bool,
}

impl Default for LeakUi {
    fn default() -> Self {
        Self { tstop: "100m".into(), view: None, to_board: false }
    }
}

/// A resistance for a row: "470kΩ".
fn ohms(r: f64) -> String {
    format!("{}Ω", sim_core::format_value(r))
}

impl SchEditor {
    /// The leak check's answer as the board's input: the gates that broke with the leak current, the nets' voltages.
    pub(crate) fn leak_board_input(&self) -> Result<pcb_core::surfleak::LeakInput, String> {
        match &self.leak.view {
            Some(Ok(r)) => {
                let broken = r.paths.iter().filter_map(|p| p.current().map(|a| (p.to.clone(), p.part.clone(), a)));
                Ok(pcb_core::surfleak::LeakInput::from_check(r.peaks.clone(), broken, &r.drive_nets, &r.gate_volts))
            }
            Some(Err(e)) => Err(e.clone()),
            None => Err("回路図の「汚れの漏れの点検」がまだです。回路図の解析の「壊れたとき」から先に実行してください".into()),
        }
    }

    /// The check on this thread (tests, the start-up argument `--leak-map`).
    pub fn run_leak_now(&mut self) {
        self.leak_job(false);
    }


    /// `run_leak` on another thread, as the button does.
    pub fn start_leak(&mut self) {
        self.leak_job(true);
    }

    fn leak_job(&mut self, background: bool) {
        let ready = (|| {
            let tstop = parse_value(&self.leak.tstop).filter(|t| *t > 0.0).ok_or("計算する時間を 0 より大きい数 (秒) で入れてください (例: 100m)")?;
            let c = self.sim_circuit().map_err(|e| e.join(" / "))?;
            Ok::<_, String>((tstop, c))
        })();
        let sch = self.sch.clone();
        let compute = move || {
            let (tstop, c) = ready?;
            leak_check(&sch, &c, &LeakSettings { tran: sim_core::TranSettings { tstop, tstep: sim_core::auto_tstep(tstop), uic: false }, from: vec![], to: vec![] })
        };
        self.run_job(background, "汚れの漏れの点検", compute, |s, result| {
            s.status = match &result {
                Ok(r) => match r.paths.first().and_then(|p| p.threshold.map(|t| (p, t))) {
                    Some((p, t)) => format!("汚れの漏れ: 一番弱いのは {} → {} ({} 以下で壊れます)", p.from, p.to, ohms(t)),
                    None => "汚れの漏れ: 1kΩ の漏れでも壊れる所はありません".into(),
                },
                Err(e) => format!("汚れの漏れの点検ができませんでした: {e}"),
            };
            s.leak.view = Some(result);
            s.mark_made("leak");
        });
    }

    pub(super) fn panel_leak(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(i18n::tr("計算する時間"));
            ui.add(egui::TextEdit::singleline(&mut self.leak.tstop).desired_width(50.0)).on_hover_text(i18n::tr("1 回の過渡解析の長さ (秒)。電源を入れてから、ふだんの切り替え (上下のトランジスタを順に入れる) が一通り入る長さにします。1 か所につき 4〜5 回計算します"));
            ui.label("s");
        });
        if ui.button(i18n::tr("漏れの弱い所を探す")).on_hover_text(i18n::tr("高い電圧のネットと、トランジスタのゲート・ベースの間に、汚れの漏れの抵抗 (10MΩ〜1kΩ) を入れて過渡解析し、部品が壊れ始める抵抗を探します。値が大きいほど、少しの汚れで壊れる弱い所です")).clicked() {
            self.start_leak();
        }
        let Some(view) = &self.leak.view else { return };
        let r = match view {
            Ok(r) => r,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        if !r.baseline.is_empty() {
            ui.label(egui::RichText::new(i18n::trf!("漏れがなくても {} 件の指摘があります (数えていません)", r.baseline.len())).small().color(crate::theme::warn())).on_hover_text(r.baseline.join("\n"));
        }
        if r.paths.iter().any(|p| p.threshold.is_some())
            && ui.button(i18n::tr("基板で確かめる")).on_hover_text(i18n::tr("基板の表面を汚れの膜として解き、高い電圧の銅から壊れるゲートへ表面を伝って入る漏れを、どこまで汚れると壊れるかで出します (基板のタブの「ノイズの地図」の「汚れの漏れ」)。ガードの線や離し方の効きが見えます")).clicked()
        {
            self.leak.to_board = true;
        }
        egui::Grid::new("leak_rows").num_columns(3).striped(true).spacing([10.0, 2.0]).show(ui, |ui| {
            for h in ["どこから → どこへ", "壊れ始める漏れ", "壊れる部品"] {
                ui.label(egui::RichText::new(i18n::tr(h)).small().strong());
            }
            ui.end_row();
            for p in &r.paths {
                ui.label(format!("{} ({}V) → {} ({})", p.from, sim_core::format_value(p.from_volts.round()), p.to, p.part));
                match (p.threshold, &p.finding) {
                    (Some(t), Some(f)) => {
                        let weak = t >= 470e3;
                        let color = if weak { crate::theme::error() } else { crate::theme::warn() };
                        ui.label(egui::RichText::new(i18n::trf!("{} 以下", ohms(t))).color(color)).on_hover_text(i18n::trf!(
                            "この抵抗の漏れで約 {}A 流れ込みます。きれいな基板の表面は 1000MΩ 以上ですが、ほこり・塩分・虫・湿気で MΩ から kΩ まで下がります。{}\n\n{}",
                            sim_core::format_value(p.current().unwrap_or(0.0)),
                            if weak { "1MΩ 前後で壊れるのは、湿った汚れで起こりうる弱い所です。ゲートを下げる抵抗を小さくする、パターンを離す・スリットを入れる、防湿のコーティングで強くなります" } else { "かなり汚れないと届きません" },
                            f
                        ));
                        ui.label(p.broken.clone().unwrap_or_default());
                    }
                    _ => {
                        ui.label(egui::RichText::new(i18n::tr("1kΩ でも壊れない")).color(crate::theme::ok()));
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sample: a 100 V half bridge whose gates are held down by 10 kΩ; the low gate is weak to a leak, and the section draws.
    #[test]
    fn the_sample_finds_the_weak_gate() {
        let mut e = SchEditor::default();
        e.load_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/gate_leak.schjson"));
        e.run_leak_now();
        let r = e.leak.view.as_ref().unwrap().as_ref().unwrap();
        assert!(r.paths.iter().any(|p| p.part == "Q2" && p.threshold.is_some_and(|t| t >= 100e3)), "{:?}", r.paths);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| e.panel_leak(ui));
        out.textures_delta.clear();
    }
}
