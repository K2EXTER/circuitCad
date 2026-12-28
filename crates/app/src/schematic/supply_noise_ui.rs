//! "電源の雑音の予算" (candidate O2): the supply chain into a load (source → DC-DC → filter → LDO), with the switching ripple at every
//! net from the last transient run, each stage's own noise, the total, what each stage takes off at the switching frequency and
//! where a filter rings (`sim_core::supplynoise`).

use super::*;
use sim_core::supplynoise::{supply_noise, SupplyNoise};

/// The bands to add the ripple and the noise over: (label, low Hz, high Hz, what it is for).
const BANDS: [(&str, f64, f64, &str); 3] = [
    ("10 Hz〜100 kHz", 10.0, 100e3, "データシートの雑音 (µV rms) と同じ帯。スイッチングの周波数がこれより上なら、リップルは入りません"),
    ("10 Hz〜1 MHz", 10.0, 1e6, "スイッチングの周波数 (数百 kHz) とその少し上まで。ふつうはこれ"),
    ("10 Hz〜20 MHz", 10.0, 20e6, "スイッチングの高調波とスパイクまで。部品のモデルの雑音は平らとして入れてあるので、高い周波数では多めに出ます"),
];

#[derive(Default)]
pub(crate) struct SupplyNoiseView {
    /// The load's net.
    pub(super) load: String,
    band: usize,
    pub(super) result: Option<Result<SupplyNoise, String>>,
    /// Choosing the load's net on the sheet ("回路図で選ぶ").
    pub(super) pick: bool,
}

impl SupplyNoiseView {
    pub fn new() -> Self {
        Self { band: 1, ..Default::default() }
    }
    pub fn has_result(&self) -> bool {
        self.result.is_some()
    }
}

impl SchEditor {
    /// The nets a regulator's output drives: the likely loads, the last one first.
    pub(super) fn regulator_outputs(&self) -> Vec<String> {
        let flat = self.sch.flat();
        let nets = sch_core::extract(&flat);
        let mut out: Vec<String> = flat
            .components
            .iter()
            .filter_map(|c| {
                let (_, o) = sim_core::budget::regulator_pins(c)?;
                nets.iter().find(|n| n.pins.iter().any(|p| p.refdes == c.refdes && p.pin == o)).map(|n| n.name.clone())
            })
            .filter(|n| n != "GND")
            .collect();
        out.dedup();
        out.reverse();
        out
    }

    /// The budget into the chosen load, from the last transient run (run first when there is none or the schematic changed).
    pub fn run_supply_noise(&mut self) {
        if self.supply_noise.load.trim().is_empty() {
            self.supply_noise.load = self.regulator_outputs().into_iter().next().unwrap_or_default();
        }
        if self.tran.as_ref().is_none_or(|t| t.signature != self.signature()) {
            self.run_tran();
        }
        let (_, lo, hi, _) = BANDS[self.supply_noise.band.min(BANDS.len() - 1)];
        let temp = self.temp_c.trim().parse::<f64>().unwrap_or(T_NOM_C);
        let result = (|| {
            let t = self.tran.as_ref().ok_or("過渡解析を実行できませんでした")?;
            let tr = t.outcome.as_ref().map_err(|e| format!("過渡解析が失敗しました: {}", e.first().cloned().unwrap_or_default()))?;
            let c = self.sim_circuit().map_err(|e| e.join(" / "))?;
            supply_noise(&self.sch, &c, tr, &self.supply_noise.load, lo, hi, temp)
        })();
        self.status = match &result {
            Ok(b) => format!("電源の雑音の予算: {} の合計 {}", b.load, eng(b.hops.last().map_or(0.0, |h| h.total_rms), "V rms")),
            Err(e) => format!("電源の雑音の予算を出せませんでした: {e}"),
        };
        self.supply_noise.result = Some(result);
        self.mark_made("supplynoise");
    }

    /// A click while choosing the load: the net there becomes the load, and the budget is worked out.
    pub(super) fn pick_supply_load(&mut self, pt: Pt) {
        let Some(name) = net_at(&self.sch, pt) else {
            self.status = "そこには接続された配線・ピンがありません。部品のピンか配線の上をクリックしてください".into();
            return;
        };
        if name == "GND" {
            self.status = "GND は電圧の基準なので負荷のネットにできません。電源の線 (LDO の出力など) をクリックしてください".into();
            return;
        }
        self.supply_noise.load = name;
        self.noise_marks.clear();
        self.mark_pick("supplynoise", pt, false);
        self.noise_pick = false;
        self.supply_noise.pick = false;
        self.run_supply_noise();
    }

    /// Sets the load's net and the band (start options).
    pub fn set_supply_noise(&mut self, load: &str, band: usize) {
        self.supply_noise.load = load.to_string();
        self.supply_noise.band = band.min(BANDS.len() - 1);
    }

    pub(super) fn panel_supply_noise(&mut self, ui: &mut egui::Ui) {
        let outs = self.regulator_outputs();
        if self.supply_noise.load.is_empty() {
            self.supply_noise.load = outs.first().cloned().unwrap_or_default();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(i18n::tr("負荷のネット"));
            ui.add(egui::TextEdit::singleline(&mut self.supply_noise.load).desired_width(56.0))
                .on_hover_text(i18n::tr("雑音を見たい電源の線 (LDO の出力など)。ここから電源までを、LDO・DC-DC・コイル・ビーズ・抵抗をたどって鎖にします"));
            if !outs.is_empty() {
                egui::ComboBox::from_id_salt("supply_noise_load").selected_text(i18n::tr("候補")).width(44.0).show_ui(ui, |ui| {
                    for n in &outs {
                        ui.selectable_value(&mut self.supply_noise.load, n.clone(), n).on_hover_text(i18n::tr("レギュレータの出力"));
                    }
                });
            }
            if crate::widgets::pick_button(ui, self.supply_noise.pick).on_hover_text(i18n::tr("押してから回路図のピンや配線をクリックすると、そのネットを負荷にして、すぐ計算します")).clicked() {
                self.supply_noise.pick = !self.supply_noise.pick;
                self.noise_pick = self.supply_noise.pick;
                self.z_pick = false;
                self.pz_pick = false;
                self.loop_pick = false;
                self.pick_probe = false;
                self.pick_hover = None;
                if self.supply_noise.pick {
                    self.status = "雑音を見たい電源の線をクリックしてください".into();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(i18n::tr("帯"));
            egui::ComboBox::from_id_salt("supply_noise_band").selected_text(BANDS[self.supply_noise.band].0).show_ui(ui, |ui| {
                for (k, b) in BANDS.iter().enumerate() {
                    ui.selectable_value(&mut self.supply_noise.band, k, b.0).on_hover_text(i18n::tr_dyn(b.3));
                }
            });
        });
        if ui
            .button(i18n::tr("計算する"))
            .on_hover_text(i18n::tr("最後の過渡解析の後ろ半分から、鎖のネットごとのスイッチングのリップルを読み、DC-DC を理想の電源に置き換えたノイズ解析で、LDO などの段の自分の雑音を出します。過渡解析が無いか回路図が変わっていれば、先に実行します。過渡解析は、スイッチングの周期が数百回入る長さで"))
            .clicked()
        {
            self.run_supply_noise();
        }
        let Some(result) = &self.supply_noise.result else { return };
        let b = match result {
            Ok(b) => b,
            Err(e) => {
                ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
                return;
            }
        };
        if let Some(f) = b.fsw {
            ui.label(i18n::trf!("スイッチングの周波数: {}", eng(f, "Hz")));
        }
        ui.colored_label(crate::theme::warn(), i18n::tr_dyn(&b.verdict));
        let v = |x: f64| eng(x, "V");
        egui::ScrollArea::horizontal().id_salt("supply_noise_scroll").show(ui, |ui| {
        egui::Grid::new("supply_noise_grid").num_columns(8).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
            let heads = [
                ("ネット", "鎖のネット。電源から負荷の順"),
                ("段", "そのネットに来る前の段"),
                ("合計", "√(リップル² + 雑音²)"),
                ("下げた", "その段がスイッチングの周波数の線を何 dB 下げたか"),
                ("リップル", "過渡解析の、帯の中のリップルの実効値 (スイッチングの線と高調波・揺れ)"),
                ("スイッチ", "スイッチングの周波数の線の振幅"),
                ("p-p", "後ろ半分の最大と最小の差。スパイク込み"),
                ("雑音", "その段までの部品の雑音 (熱・ショット・1/f) の帯の実効値。DC-DC を理想の電源にして計算"),
            ];
            for (h, tip) in heads {
                ui.label(egui::RichText::new(i18n::tr_dyn(h)).strong()).on_hover_text(i18n::tr_dyn(tip));
            }
            ui.end_row();
            for h in &b.hops {
                ui.label(format!("{} ({:.2} V)", h.net, h.volts)).on_hover_text(i18n::tr_dyn(&h.hint));
                ui.label(i18n::tr_dyn(&h.stage.label())).on_hover_text(i18n::tr_dyn(&h.hint));
                ui.label(egui::RichText::new(v(h.total_rms)).strong());
                let atten = match (h.atten_db, h.peaking) {
                    (Some(a), Some((f, g))) => egui::RichText::new(format!("{a:.0} dB ⚠ {} +{g:.0} dB", eng(f, "Hz"))).color(crate::theme::warn()),
                    (Some(a), None) => egui::RichText::new(format!("{a:.0} dB")),
                    (None, Some((f, g))) => egui::RichText::new(format!("⚠ {} +{g:.0} dB", eng(f, "Hz"))).color(crate::theme::warn()),
                    (None, None) => egui::RichText::new("—"),
                };
                ui.label(atten).on_hover_text(i18n::tr("⚠ は、その段が受け取ったより大きく出している周波数 (LC の共振で持ち上げている)"));
                ui.label(v(h.ripple_rms));
                ui.label(if h.line > 1e-9 { v(h.line) } else { "—".into() });
                ui.label(v(h.pp));
                ui.label(h.noise_rms.map_or("—".into(), v)).on_hover_text(h.noise_top.as_ref().map_or(String::new(), |t| i18n::trf!("いちばん多いのは {}", t)));
                ui.end_row();
            }
        });
        });
        for h in b.hops.iter().skip(1) {
            ui.label(egui::RichText::new(format!("{}: {}", i18n::tr_dyn(&h.stage.label()), i18n::tr_dyn(&h.hint))).small());
        }
        for n in &b.notes {
            ui.label(egui::RichText::new(i18n::tr_dyn(n)).small().weak());
        }
        ui.label(egui::RichText::new(i18n::tr("目安です: リップルは過渡解析の波形から、雑音はノイズ解析からで、2 つは無関係として二乗で足しています。部品のモデルの雑音は、データシートの帯の外も平らとして入れてあります")).small().weak());
    }
}
