//! M3: the op amp and regulator models made in the form, measured the way the bundled ones are compared with their data
//! sheets (`sim_core::model_meas`), next to the values typed from the data sheet: one table, the gap in orange over 5 %. The same for
//! a voltage reference, a SET-pin LDO and a buck; the logic IC is in `logic/measure.rs`, the pages of the rows in `sheet_page.rs`.

use super::*;
use part_lib::fit::{self, Fitted};
use part_lib::passive::eng;
use part_lib::fit::regulator::Noise;
use sim_core::model_meas::{self, BuckTest, Measured, ReferenceTest, RegulatorTest, SetLdoTest};

/// One line of the table: what, the data sheet's value, the model's, the unit and the conditions.
#[derive(Clone, Debug)]
pub struct CompareRow {
    pub item: String,
    pub datasheet: f64,
    pub model: f64,
    pub unit: &'static str,
    pub condition: String,
}

fn row(m: &[Measured], key: &str, item: &'static str, want: f64, unit: &'static str) -> Option<CompareRow> {
    let x = m.iter().find(|x| x.key == key)?;
    (want.is_finite() && want != 0.0).then(|| CompareRow { item: item.into(), datasheet: want, model: x.value, unit, condition: x.condition.clone() })
}

/// The op amp's figures against its readings, measured on a `vs` V supply; the open-loop gain and the short-circuit current on
/// `vs_hi` V, where the data sheets often give them (LM358: AOL at 15 V, ISC at 10 V; the rest at 5 V).
pub fn compare_opamp(s: &fit::OpampSpec, f: &Fitted, vs: f64, vs_hi: f64) -> Result<Vec<CompareRow>, String> {
    let name = f.text.split_whitespace().nth(1).unwrap_or("X").to_string();
    let mut m = model_meas::opamp(&name, &f.text, vs)?;
    if (vs_hi - vs).abs() > 1e-9 {
        let hi = model_meas::opamp(&name, &f.text, vs_hi)?;
        m.retain(|x| !matches!(x.key, "aol" | "isc"));
        m.extend(hi.into_iter().filter(|x| matches!(x.key, "aol" | "isc")));
    }
    let rows = [
        row(&m, "aol", "開ループ利得", s.aol_db, "dB"),
        row(&m, "gbw", "GBW (単位利得の周波数)", s.gbw, "Hz"),
        s.pm.and_then(|pm| row(&m, "pm", "位相余裕", pm, "°")),
        row(&m, "sr", "スルーレート", s.sr, "V/s"),
        row(&m, "vos", "入力オフセット電圧", s.vos.abs(), "V"),
        row(&m, "ib", "入力バイアス電流", s.ib.abs(), "A"),
        row(&m, "iq", "電源電流 (1 回路)", s.iq, "A"),
        row(&m, "hu", "出力の振れ幅 (正の電源から)", s.hu, "V"),
        row(&m, "hl", "出力の振れ幅 (負の電源から)", s.hl, "V"),
        row(&m, "isc", "出力の短絡電流", s.isc, "A"),
        row(&m, "en", "入力換算の雑音 (1 kHz)", s.en, "V/√Hz"),
    ];
    Ok(rows.into_iter().flatten().collect())
}

/// The regulator's figures against its readings: at the table's input (6.25 V when not given), 5 mA of load (the minimum load
/// of an adjustable one), the load step and the dropout at 0.5 A.
pub fn compare_regulator(s: &fit::RegulatorSpec, f: &Fitted) -> Result<Vec<CompareRow>, String> {
    let name = f.text.split_whitespace().nth(1).unwrap_or("X").to_string();
    let vin0 = s.vin0.unwrap_or(6.25).max(s.vout + s.vdo0 + 1.0);
    let light = if s.adjustable { s.min_load.unwrap_or(10e-3).max(1e-3) } else { 5e-3 };
    let heavy = 0.5;
    let t = RegulatorTest { adjustable: s.adjustable, vin0, light, heavy, expected_dropout: s.vdo0 + s.rdo * heavy, rr_f: s.rr_f };
    let m = model_meas::regulator(&name, &f.text, &t)?;
    // the current limit at the input − output difference of a short (the input itself), on the line through the two points
    let ilim = {
        let [a, b] = s.ilim;
        let k = if (b.diff - a.diff).abs() > 1e-12 { (b.amps - a.amps) / (b.diff - a.diff) } else { 0.0 };
        let i = a.amps + k * (vin0 - a.diff);
        i.clamp(a.amps.min(b.amps), a.amps.max(b.amps))
    };
    let rows = [
        row(&m, "vout", if s.adjustable { "基準電圧" } else { "出力電圧" }, s.vout, "V"),
        row(&m, "line", "ライン・レギュレーション (1 V あたり)", s.line, "V/V"),
        row(&m, "load", "ロード・レギュレーション (出力抵抗)", s.rout, "Ω"),
        row(&m, "iq", if s.adjustable { "ADJ の電流" } else { "グラウンド電流" }, if s.adjustable { s.iadj } else { s.iq }, "A"),
        row(&m, "dropout", "ドロップアウト (0.5 A)", s.vdo0 + s.rdo * heavy, "V"),
        row(&m, "ilim", "電流制限 (短絡)", ilim, "A"),
        row(&m, "rr", "リップル除去", s.rr, "dB"),
    ];
    Ok(rows.into_iter().flatten().collect())
}

/// The band of a noise value (the same frequency twice: a density, taken at 1 kHz) and the value itself.
fn noise_band(n: &Noise) -> ((f64, f64), f64) {
    match *n {
        Noise::Rms { rms, f_low, f_high } => ((f_low, f_high), rms),
        Noise::Density { density } => ((1e3, 1e3), density),
    }
}

fn model_name(f: &Fitted) -> String {
    f.text.split_whitespace().nth(1).unwrap_or("X").to_string()
}

/// The voltage reference's figures against its readings: at the table's input, the regulation and the dropout at 10 mA (or half of
/// what it can give).
pub fn compare_reference(s: &fit::ReferenceSpec, f: &Fitted) -> Result<Vec<CompareRow>, String> {
    let load = (s.isc_src.min(s.isc_snk) / 2.0).min(10e-3);
    let (band, noise) = noise_band(&s.noise);
    let t = ReferenceTest {
        vout: s.vout,
        vin0: s.vin0.unwrap_or(s.vout + 2.0),
        nr: s.nr.is_some(),
        temp_pin: s.temp_pin.is_some(),
        load,
        expected_dropout: s.vdo0 + s.rdo * load,
        noise_band: band,
        noise_lf: s.noise_lf.is_some(),
    };
    let m = model_meas::reference(&model_name(f), &f.text, &t)?;
    let unit = if band.1 > band.0 { "V rms" } else { "V/√Hz" };
    let rows = [
        row(&m, "vout", "出力電圧", s.vout, "V"),
        row(&m, "line", "ライン・レギュレーション", s.line_ppm_v, " ppm/V"),
        row(&m, "load_src", "ロード・レギュレーション (吐き出し)", s.load_src_ppm_ma, " ppm/mA"),
        row(&m, "load_snk", "ロード・レギュレーション (吸い込み)", s.load_snk_ppm_ma, " ppm/mA"),
        row(&m, "iq", "電源電流 (無負荷)", s.iq, "A"),
        row(&m, "dropout", "ドロップアウト", t.expected_dropout, "V"),
        row(&m, "isc_src", "短絡電流 (吐き出し)", s.isc_src, "A"),
        row(&m, "isc_snk", "短絡電流 (吸い込み)", s.isc_snk, "A"),
        row(&m, "noise", "出力雑音", noise, unit),
        s.noise_lf.as_ref().and_then(|n| row(&m, "noise_lf", "出力雑音 (0.1〜10 Hz)", n.pp, "Vp-p")),
        s.temp_pin.as_ref().and_then(|p| row(&m, "temp_pin", "TEMP ピンの電圧 (27 ℃)", p.v25 + 2.0 * p.slope, "V")),
    ];
    Ok(rows.into_iter().flatten().collect())
}

/// The SET-pin LDO's figures against its readings: at the table's input, up to half of the current limit there.
pub fn compare_setldo(s: &fit::SetLdoSpec, f: &Fitted) -> Result<Vec<CompareRow>, String> {
    let ((band, noise), (iset_band, iset_noise)) = (noise_band(&s.noise), noise_band(&s.iset_noise));
    let t = SetLdoTest {
        iset: s.iset,
        vin0: s.vin0,
        dropout: (s.vdo0, s.rdo),
        limits: [(s.ilim[0].diff, s.ilim[0].amps), (s.ilim[1].diff, s.ilim[1].amps)],
        en_threshold: s.en_threshold,
        pg: s.pg.is_some(),
        ilim_pin: s.ilim_pin.as_ref().map(|p| (p.ratio, p.threshold)),
        noise_band: band,
        iset_noise_band: iset_band,
    };
    let (m, heavy) = model_meas::setldo(&model_name(f), &f.text, &t)?;
    let per = |b: (f64, f64), rms: &'static str, density: &'static str| if b.1 > b.0 { rms } else { density };
    let same_limit = (s.ilim[0].amps - s.ilim[1].amps).abs() < 1e-12;
    let rows = [
        row(&m, "iset", "SET の電流", s.iset, "A"),
        row(&m, "line_iset", "SET の電流のライン・レギュレーション", s.line_iset, "A/V"),
        row(&m, "rout", "ロード・レギュレーション (出力抵抗)", s.rout, "Ω"),
        row(&m, "dropout", "ドロップアウト", s.vdo0 + s.rdo * heavy, "V"),
        row(&m, "iq", "GND の電流 (軽い負荷)", s.iq, "A"),
        row(&m, "iq_load", "GND の電流 (重い負荷)", s.iq + s.iq_per_a * heavy, "A"),
        row(&m, "iq_off", "止めたときの電流", s.iq_off, "A"),
        row(&m, "ilim1", "電流制限", s.ilim[0].amps, "A"),
        if same_limit { None } else { row(&m, "ilim2", "電流制限 (差が大きいとき)", s.ilim[1].amps, "A") },
        row(&m, "ilim_pin", "ILIM ピンの制限", heavy, "A"),
        s.en_threshold.and_then(|v| row(&m, "en", "EN のしきい値", v, "V")),
        row(&m, "noise", "出力雑音 (増幅器)", noise, per(band, "V rms", "V/√Hz")),
        row(&m, "iset_noise", "SET の電流の雑音", iset_noise, per(iset_band, "A rms", "A/√Hz")),
    ];
    Ok(rows.into_iter().flatten().collect())
}

/// The buck's figures against its readings, from short transient analyses of a converter at the loop figure's output.
pub fn compare_buck(s: &fit::BuckSpec, f: &Fitted) -> Result<Vec<CompareRow>, String> {
    let Some(l) = &s.loop_point else { return Err("ループの図の欄が空です".into()) };
    let rt = s.fsw.rt.first().filter(|_| s.fsw.rt.len() >= 2).map(|q| (q[0], q[1] * 1e3));
    let t = BuckTest { vref: s.vref, vout: l.vout, cout: l.cout, bandwidth: l.bw, uvlo: s.uvlo[0], en: s.en.is_some(), rt, fsw: s.fsw.open * 1e3, iss: s.iss, tss: s.tss, limit: s.ihs_limit };
    let m = model_meas::buck(&model_name(f), &f.text, &t)?;
    let rows = [
        row(&m, "vref", "FB の電圧", s.vref, "V"),
        row(&m, "fsw", if rt.is_some() { "周波数 (RT 開放)" } else { "周波数" }, t.fsw, "Hz"),
        rt.and_then(|(_, hz)| row(&m, "fsw_rt", "周波数 (RT の表の点)", hz, "Hz")),
        row(&m, "rds_hs", "上側のオン抵抗", s.rds_hs, "Ω"),
        row(&m, "rds_ls", "下側のオン抵抗", s.rds_ls, "Ω"),
        row(&m, "ihs", "上側の電流制限", s.ihs_limit, "A"),
        row(&m, "iq", "動作中の電源電流", s.iq, "A"),
        row(&m, "ishdn", "止めたときの電流", s.i_shdn, "A"),
        s.iss.and_then(|i| row(&m, "iss", "SS ピンの電流", i, "A")),
    ];
    Ok(rows.into_iter().flatten().collect())
}

/// What a 「モデルを測ってデータシートと比べる」 gave: the table, or why there is none.
pub(super) fn measured_table(ui: &mut egui::Ui, id: &str, m: &Option<Result<Vec<CompareRow>, String>>) {
    match m {
        Some(Ok(rows)) => compare_table(ui, id, rows),
        Some(Err(e)) => {
            ui.colored_label(crate::theme::error(), i18n::tr_dyn(e));
        }
        None => {}
    }
}

/// The table: the gap over 5 % in orange.
pub(super) fn compare_table(ui: &mut egui::Ui, id: &str, rows: &[CompareRow]) {
    egui::Grid::new(id).num_columns(5).striped(true).show(ui, |ui| {
        for h in ["項目", "データシート", "モデル", "ずれ", "測った条件"] {
            ui.label(egui::RichText::new(i18n::tr(h)).strong());
        }
        ui.end_row();
        for r in rows {
            let e = (r.model / r.datasheet - 1.0) * 100.0;
            let color = if e.abs() > 5.0 { crate::theme::warn() } else { ui.visuals().text_color() };
            ui.label(i18n::tr_dyn(&r.item));
            ui.label(format!("{}{}", eng(r.datasheet), r.unit));
            ui.label(format!("{}{}", eng(r.model), r.unit));
            ui.colored_label(color, format!("{e:+.1}%"));
            ui.label(egui::RichText::new(&r.condition).small());
            ui.end_row();
        }
    });
}

impl PartForm {
    /// The voltage reference's model measured against its boxes.
    pub(super) fn reference_measure(&mut self) {
        let (name, source) = (self.linear_name("VREF"), self.linear_source());
        if let Some(Ok(f)) = &self.vref.result {
            self.vref.measured = Some(self.vref.spec(&name, &source).and_then(|s| compare_reference(&s, f)));
        }
    }

    pub(super) fn setldo_measure(&mut self) {
        let (name, source) = (self.linear_name("LDO"), self.linear_source());
        if let Some(Ok(f)) = &self.setldo.result {
            self.setldo.measured = Some(self.setldo.spec(&name, &source).and_then(|s| compare_setldo(&s, f)));
        }
    }

    pub(super) fn buck_measure(&mut self) {
        let (name, source) = (self.linear_name("BUCK"), self.linear_source());
        if let Some(Ok(f)) = &self.buck.result {
            self.buck.measured = Some(self.buck.spec(&name, &source).and_then(|s| compare_buck(&s, f)));
        }
    }

    /// Every model made in the form that can be measured, against its boxes (`--form-measure`).
    pub fn measure_models(&mut self) {
        self.report_open = true;
        let (name, source) = (self.linear_name("X"), self.linear_source());
        if let (Ok(s), Some(Ok(f))) = (self.opamp.spec(&name, &source), &self.opamp.result) {
            let (vs, hi) = self.opamp.meas_supplies();
            self.opamp.measured = Some(compare_opamp(&s, f, vs, hi));
        }
        if let (Ok(s), Some(Ok(f))) = (self.reg.spec(&name, &source), &self.reg.result) {
            self.reg.measured = Some(compare_regulator(&s, f));
        }
        self.reference_measure();
        self.setldo_measure();
        self.buck_measure();
        if !self.logic.message.is_empty() {
            self.logic_measure();
        }
    }
}

/// One line of the report card: which section, what, the conditions, the data sheet's value and the model's.
#[derive(Clone, Debug)]
pub struct ReportRow {
    pub section: &'static str,
    pub item: String,
    pub condition: String,
    pub datasheet: f64,
    pub model: f64,
    pub unit: String,
    /// Shown for comparison only (the fit does not aim at it).
    pub compare_only: bool,
}

impl PartForm {
    /// The report card (M3): every model made in the form's sections against its data sheet, in one list: the fits' own rows (a
    /// diode's forward points, a MOSFET's RDS(on), a reference's PSRR, a buck's frequency …) and the op amp's and regulator's
    /// measured tables.
    pub fn report_rows(&self) -> Vec<ReportRow> {
        let fitted: [(&'static str, Option<&Result<Fitted, String>>); 17] = [
            ("ダイオード", self.dio_result.as_ref()),
            ("MOSFET", self.mos.result.as_ref()),
            ("トランジスタ", self.bjt.result.as_ref()),
            ("ダーリントン", self.darl.result.as_ref()),
            ("フォトカプラ", self.opto.result.as_ref()),
            ("フォトダイオード", self.pd.result.as_ref()),
            ("オペアンプ", self.opamp.result.as_ref()),
            ("レギュレータ", self.reg.result.as_ref()),
            ("電圧基準", self.vref.result.as_ref()),
            ("SET ピンの LDO", self.setldo.result.as_ref()),
            ("降圧 DC-DC", self.buck.result.as_ref()),
            ("NTC", self.ntc.result.as_ref()),
            ("水晶", self.xtal.result.as_ref()),
            ("TVS", self.tvs.result.as_ref()),
            ("ツェナー", self.zener.result.as_ref()),
            ("コンパレータ", self.cmp.result.as_ref()),
            ("リレー", self.relay.result.as_ref()),
        ];
        let mut out = vec![];
        for (section, r) in fitted {
            if let Some(Ok(f)) = r {
                out.extend(f.rows.iter().map(|x| ReportRow { section, item: x.item.clone(), condition: x.at.clone(), datasheet: x.datasheet, model: x.model, unit: x.unit.clone(), compare_only: x.compare_only }));
            }
        }
        for (section, m) in [
            ("オペアンプ (測った値)", &self.opamp.measured),
            ("レギュレータ (測った値)", &self.reg.measured),
            ("電圧基準 (測った値)", &self.vref.measured),
            ("SET ピンの LDO (測った値)", &self.setldo.measured),
            ("降圧 DC-DC (測った値)", &self.buck.measured),
            ("ロジック IC (測った値)", &self.logic_measured),
        ] {
            if let Some(Ok(rows)) = m {
                out.extend(rows.iter().map(|x| ReportRow { section, item: x.item.clone(), condition: x.condition.clone(), datasheet: x.datasheet, model: x.model, unit: x.unit.to_string(), compare_only: false }));
            }
        }
        out
    }

    /// The report card's box: the rows (the gap over 5 % in orange), the worst gap, and a button to copy them as a table.
    pub(super) fn report_ui(&mut self, ui: &mut egui::Ui) {
        let rows = self.report_rows();
        if rows.is_empty() {
            return;
        }
        let pages = self.sheet_pages(&rows);
        let paged = self.sheet.has_doc();
        egui::CollapsingHeader::new(i18n::tr("成績表: 作ったモデルとデータシートのずれ (全部の欄)")).id_salt("report_card").default_open(self.report_open).show(ui, |ui| {
            let gap = |r: &ReportRow| (r.model / r.datasheet - 1.0) * 100.0;
            let worst = rows.iter().filter(|r| !r.compare_only && r.datasheet != 0.0).map(|r| gap(r).abs()).fold(0.0, f64::max);
            let over = rows.iter().filter(|r| !r.compare_only && gap(r).abs() > 5.0).count();
            ui.label(i18n::trf!("{} 行、いちばん大きいずれ {worst:.1} %、5 % を超える行 {over}", rows.len()));
            if ui.button(i18n::tr("表を写す")).on_hover_text(i18n::tr("成績表を、表計算に貼れる形 (タブ区切り) でクリップボードに写します")).clicked() {
                let mut t = String::from("欄\t項目\t条件\tデータシート\tモデル\t単位\tずれ %\tページ\n");
                for (r, p) in rows.iter().zip(&pages) {
                    let page = p.as_ref().map(|p| (p.page + 1).to_string()).unwrap_or_default();
                    t += &format!("{}\t{}\t{}\t{}\t{}\t{}\t{:.2}\t{page}\n", r.section, r.item, r.condition, r.datasheet, r.model, r.unit, gap(r));
                }
                ui.ctx().copy_text(t);
            }
            egui::ScrollArea::vertical().max_height(300.0).id_salt("report_rows").show(ui, |ui| {
                egui::Grid::new("report_grid").num_columns(7).striped(true).show(ui, |ui| {
                    for h in ["欄", "項目"] {
                        ui.label(egui::RichText::new(i18n::tr(h)).strong());
                    }
                    // (the page beside the item: the data sheet's window often covers the right end of the table)
                    if paged {
                        ui.label(egui::RichText::new("PDF").strong()).on_hover_text(i18n::tr("開いているデータシートで、この値があるページ。緑は、表にこの値があるか、図から読んだもの。「?」は、同じ項目の行はあるが値が違うもの"));
                    }
                    for h in ["条件", "データシート", "モデル", "ずれ"] {
                        ui.label(egui::RichText::new(i18n::tr(h)).strong());
                    }
                    ui.end_row();
                    for (r, p) in rows.iter().zip(&pages) {
                        let e = gap(r);
                        let color = if r.compare_only { ui.visuals().weak_text_color() } else if e.abs() > 5.0 { crate::theme::warn() } else { ui.visuals().text_color() };
                        ui.label(i18n::tr_dyn(r.section));
                        ui.label(i18n::tr_dyn(&r.item));
                        if paged {
                            self.page_button(ui, p.as_ref());
                        }
                        ui.label(egui::RichText::new(&r.condition).small());
                        ui.label(format!("{}{}", eng(r.datasheet), r.unit));
                        ui.label(format!("{}{}", eng(r.model), r.unit));
                        ui.colored_label(color, format!("{e:+.1}%{}", if r.compare_only { i18n::tr(" (比べるだけ)") } else { "" }));
                        ui.end_row();
                    }
                });
            });
        });
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// The report card gathers the sections' rows: the voltage reference's PSRR points and the op amp's measured table, each
    /// under its section.
    #[test]
    fn the_report_card_gathers_every_made_model() {
        let mut f = PartForm::default();
        assert!(f.report_rows().is_empty());
        f.refldo_example_and_make(super::super::refldo::RefLdo::Reference);
        f.opamp_example_and_make();
        f.measure_models();
        let rows = f.report_rows();
        let n = |s: &str| rows.iter().filter(|r| r.section == s).count();
        assert_eq!(n("電圧基準"), 7, "the PSRR points");
        assert!(n("オペアンプ (測った値)") >= 9, "{rows:?}");
    }

    /// The examples of the reference, the SET-pin LDO, the buck and the logic IC measure within 5 % of what was typed.
    #[test]
    fn the_examples_measure_as_they_were_typed() {
        let mut f = PartForm::default();
        f.refldo_example_and_make(super::super::refldo::RefLdo::Reference);
        f.refldo_example_and_make(super::super::refldo::RefLdo::SetLdo);
        f.buck_example_and_make();
        f.logic_example(true);
        f.measure_models();
        let rows = f.report_rows();
        for (section, n) in [("電圧基準 (測った値)", 11), ("SET ピンの LDO (測った値)", 13), ("降圧 DC-DC (測った値)", 9), ("ロジック IC (測った値)", 3)] {
            let of: Vec<&ReportRow> = rows.iter().filter(|r| r.section == section).collect();
            assert_eq!(of.len(), n, "{section}: {of:#?}");
            for r in of {
                assert!((r.model / r.datasheet - 1.0).abs() < 0.05, "{r:?}");
            }
        }
    }

    /// The real data sheet, when it is there (microohm-meter/, not in the repository): the pages of the TPS62933's rows.
    #[test]
    fn the_rows_know_their_page_in_the_data_sheet() {
        let pdf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/tps62933.pdf");
        if !pdf.is_file() {
            return;
        }
        let mut f = PartForm::default();
        f.buck_example_and_make();
        f.buck_measure();
        f.name = "TPS62933".into();
        let rows = f.report_rows();
        assert!(f.sheet_pages(&rows).iter().all(Option::is_none), "no PDF open");
        f.sheet.load(&pdf);
        let pages = f.sheet_pages(&rows);
        let of = |item: &str| rows.iter().zip(&pages).find(|(r, _)| r.item == item).unwrap().1.clone().map(|p| (p.page + 1, p.found));
        use super::super::sheet_page::Found::Value;
        assert_eq!([of("FB の電圧"), of("動作中の電源電流"), of("上側のオン抵抗"), of("SS ピンの電流"), of("fSW")], [6, 6, 6, 7, 7].map(|p| Some((p, Value))));
    }
}
