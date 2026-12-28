//! 「かんたん作成」 for the noise parts: a ferrite bead (DC resistance and its |Z| and R curves: `fit::emi::BeadSpec`) or a
//! common-mode choke (its common-mode and differential-mode curves: `fit::emi::CmChokeSpec`), the model fitted to the curves
//! as `ccad fit` does. A curve is typed as lines of "MHz Ω [Ω]", or read from the maker's product page chart saved as SVG
//! (`datasheet::zf_chart`: the axes from the tick labels, |Z|, R and X told apart by colour). Beads of one series can be kept
//! as a table (`part_lib::bead::Series`, the `*.bead.json` of the bundled BLM18PG and BLM18AG): a row per value added from the
//! form, the table saved, and all its rows made into parts at once (`PartForm::batch`).

use super::*;
use datasheet::zf_chart::{Role, ZfChart};
use part_lib::bead;
use part_lib::fit::{self, Fitted};
use part_lib::fit::emi::{AtFreq, BeadSpec, CmChokeSpec, Curve};

/// The pins of a bead's model, found by name.
const BEAD_ROLES: &[(&str, &[&str])] = &[("端子 1", &["1", "A"]), ("端子 2", &["2", "B"])];
/// The pins of a choke's model (`.subckt NAME a1 a2 b1 b2`).
const CHOKE_ROLES: &[(&str, &[&str])] = &[("巻線 A の始め", &["A1"]), ("巻線 A の終わり", &["A2"]), ("巻線 B の始め", &["B1"]), ("巻線 B の終わり", &["B2"])];

/// The noise part's boxes.
#[derive(Clone, Default)]
pub struct EmiInput {
    /// A common-mode choke (else a bead).
    pub choke: bool,
    /// The row of "作る部品" the box last followed (a choke's row starts it as a choke).
    row_seen: Option<&'static str>,
    pub rdc: String,
    /// The rated current at 85 °C, and at 125 °C (a table may give only one).
    pub i85: String,
    pub i125: String,
    /// The table's |Z| at 100 MHz and its tolerance as written ("±25 %").
    pub z100: String,
    pub tol: String,
    /// A bead's curve, or a choke's common-mode curve: lines of "MHz |Z| [R]".
    pub curve: String,
    /// A choke's differential-mode curve: "MHz |Z|", or "MHz dB" (S21, negative) when `dm_ref` holds the ports' Ω.
    pub dm_curve: String,
    pub dm_ref: String,
    pub sections: String,
    pub dm_sections: String,
    pub between_lines: bool,
    /// The chart last read from an SVG (what was found, for the message), and which box it went to.
    pub chart: Option<ZfChart>,
    pub result: Option<Result<Fitted, String>>,
    pub message: Option<(bool, String)>,
    /// The series table being made (beads), and what was last done with it.
    pub series: Option<bead::Series>,
    pub series_msg: Option<(bool, String)>,
}

/// A number of a box (SPICE suffixes; a frequency's M is mega).
fn num(label: &str, t: &str) -> Result<f64, String> {
    parse_ohm(t).filter(|v| v.is_finite()).ok_or_else(|| format!("{label}「{}」を数で入れてください (例: 0.1、350m)", t.trim()))
}

fn opt(label: &str, t: &str) -> Result<Option<f64>, String> {
    if t.trim().is_empty() { Ok(None) } else { num(label, t).map(Some) }
}

fn g(v: f64) -> String {
    fit::num::g(v, 4)
}

/// The lines of a curve box: (MHz, first value, second value if any).
fn curve_lines(label: &str, text: &str) -> Result<Vec<(f64, f64, Option<f64>)>, String> {
    let mut out = vec![];
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
        let t: Vec<&str> = line.split(|c: char| c.is_whitespace() || c == ',').filter(|s| !s.is_empty()).collect();
        let f = t.first().and_then(|s| s.trim_end_matches("MHz").parse::<f64>().ok());
        let a = t.get(1).and_then(|s| s.parse::<f64>().ok());
        let b = t.get(2).and_then(|s| s.parse::<f64>().ok());
        match (f, a) {
            (Some(f), Some(a)) => out.push((f, a, b)),
            _ => return Err(format!("{label} {} 行目「{}」: 「MHz の周波数 値」の形で書きます (例: 100 230 210)", n + 1, line.trim())),
        }
    }
    Ok(out)
}

impl EmiInput {
    /// BLM18PG221SN1 as the bundled series holds it.
    pub fn bead_example() -> EmiInput {
        let (s, r) = bead::Series::find("BLM18PG221SN1").expect("bundled");
        let curve = s.freqs_mhz.iter().zip(r.zc.iter().zip(&r.rc)).map(|(f, (z, x))| format!("{} {} {}", g(*f), g(*z), g(*x))).collect::<Vec<_>>().join("\n");
        EmiInput { rdc: g(r.rdc), i85: r.i85.map(g).unwrap_or_default(), i125: r.i125.map(g).unwrap_or_default(), z100: g(r.z), tol: r.tol, curve, sections: "3".into(), ..Default::default() }
    }

    /// DLW21SN900SQ2 as its fit file reads it.
    pub fn choke_example() -> EmiInput {
        let spec: CmChokeSpec = match serde_json::from_str(include_str!("../../../part-lib/fits/DLW21SN900SQ2.fit.json")) {
            Ok(fit::Spec::CmChoke(s)) => s,
            _ => return EmiInput { choke: true, ..Default::default() },
        };
        let text = |c: &Curve| c.points.iter().map(|p| format!("{} {}", g(p[0]), g(p[1]))).collect::<Vec<_>>().join("\n");
        EmiInput {
            choke: true,
            rdc: g(spec.rdc),
            i85: spec.i_rated.map(g).unwrap_or_default(),
            z100: spec.z_table.as_ref().map(|t| g(t.value)).unwrap_or_default(),
            tol: "±25 %".into(),
            curve: text(&spec.cm),
            dm_curve: text(&spec.dm),
            dm_ref: spec.dm.s21_ref.map(g).unwrap_or_default(),
            sections: spec.cm.sections.to_string(),
            dm_sections: spec.dm.sections.to_string(),
            between_lines: spec.between_lines,
            ..Default::default()
        }
    }

    fn sections_of(label: &str, t: &str) -> Result<usize, String> {
        let n = if t.trim().is_empty() { 2 } else { t.trim().parse::<usize>().map_err(|_| format!("{label}の段の数は 1〜4 の整数で"))? };
        if (1..=4).contains(&n) { Ok(n) } else { Err(format!("{label}の段の数は 1〜4 で")) }
    }

    fn z_table(&self) -> Result<Option<AtFreq>, String> {
        Ok(opt("100 MHz の |Z|", &self.z100)?.map(|z| AtFreq { value: z, f: 1e8, note: format!("表の {} Ω {} (100 MHz)", g(z), self.tol.trim()) }))
    }

    fn common(&self, name: &str, source: &str, what: &str) -> Result<fit::Common, String> {
        let z = opt("100 MHz の |Z|", &self.z100)?.map_or(String::new(), |z| format!("{}Ω (100MHz) ", g(z)));
        let rated = opt("定格電流", &self.i85)?.or(opt("定格電流 (125 ℃)", &self.i125)?).map_or(String::new(), |i| format!("定格 {} A、", g(i)));
        let description = format!("{what} {z}({rated}直流抵抗 {}Ω 以下)。データシートのインピーダンスの曲線から作った等価モデル", self.rdc.trim());
        Ok(fit::Common { part: name.into(), name: name.replace(['-', '.', ' ', '#'], "_"), source: source.into(), url: String::new(), description, read: String::new(), remarks: vec![] })
    }

    pub fn bead_spec(&self, name: &str, source: &str) -> Result<BeadSpec, String> {
        let lines = curve_lines("曲線", &self.curve)?;
        let points = lines.iter().map(|l| [l.0, l.1]).collect();
        let r = lines.iter().filter_map(|l| l.2.map(|r| [l.0, r])).collect();
        Ok(BeadSpec {
            common: self.common(name, source, "チップフェライトビーズ")?,
            rdc: num("直流抵抗", &self.rdc)?,
            impedance: Curve { at: "データシートの Z-f の図 (|Z| と R)".into(), points, r, s21_ref: None, sections: Self::sections_of("曲線", &self.sections)? },
            z_table: self.z_table()?,
            i_rated: opt("定格電流", &self.i85)?.or(opt("定格電流 (125 ℃)", &self.i125)?),
        })
    }

    pub fn choke_spec(&self, name: &str, source: &str) -> Result<CmChokeSpec, String> {
        let curve = |label: &str, text: &str, s21: Option<f64>, sections: usize| -> Result<Curve, String> {
            let lines = curve_lines(label, text)?;
            Ok(Curve { at: format!("データシートの{label}の図"), points: lines.iter().map(|l| [l.0, l.1]).collect(), r: vec![], s21_ref: s21, sections })
        };
        Ok(CmChokeSpec {
            common: self.common(name, source, "コモンモードチョーク")?,
            rdc: num("直流抵抗 (巻線 1 つ)", &self.rdc)?,
            cm: curve("コモンモード", &self.curve, None, Self::sections_of("コモンモード", &self.sections)?)?,
            dm: curve("ディファレンシャルモード", &self.dm_curve, opt("S21 のポートの Ω", &self.dm_ref)?, Self::sections_of("ディファレンシャルモード", &self.dm_sections)?)?,
            z_table: self.z_table()?,
            l_table: None,
            between_lines: self.between_lines,
            k: 0.9999,
            i_rated: opt("定格電流", &self.i85)?.or(opt("定格電流 (125 ℃)", &self.i125)?),
        })
    }

    /// A chart's curves into a box: a bead's |Z| and R, or one of a choke's |Z| (`dm`: the differential one).
    pub fn fill_from_chart(&mut self, c: &ZfChart, dm: bool) -> Result<String, String> {
        let z = c.curve(Role::Z).ok_or("|Z| の曲線が見つかりません")?;
        let r = c.curve(Role::R).filter(|_| !self.choke);
        let lines: Vec<String> = c
            .sample_freqs()
            .into_iter()
            .filter_map(|f| {
                let zv = z.at(f)?;
                Some(match r.and_then(|r| r.at(f)) {
                    Some(rv) => format!("{} {} {}", g(f / 1e6), g(zv), g(rv.max(0.0))),
                    None => format!("{} {}", g(f / 1e6), g(zv)),
                })
            })
            .collect();
        if lines.len() < 3 {
            return Err("曲線から読めた点が少なすぎます".into());
        }
        let n = lines.len();
        if dm {
            self.dm_curve = lines.join("\n");
            self.dm_ref.clear();
        } else {
            self.curve = lines.join("\n");
        }
        let colours = c.curves.iter().map(|k| format!("{} {}", k.colour, match k.role { Role::Z => "|Z|", Role::R => "R", Role::X => "X", Role::Other => "?" })).collect::<Vec<_>>().join("・");
        Ok(format!("{n} 点を読みました (縦の軸は{}、曲線は {colours})。|Z| は一番上の曲線、R は |Z| の山で |Z| に重なる曲線として選んでいます。違っていたら「R と X を入れ替える」で直せます", if c.y_log { "対数" } else { "等間隔" }))
    }
}

impl PartForm {
    fn emi_name(&self) -> String {
        self.linear_name(if self.emi.choke { "CMCHOKE" } else { "FB" })
    }

    pub(super) fn emi_make(&mut self) {
        let (name, source) = (self.emi_name(), self.linear_source());
        let e = &mut self.emi;
        let spec = if e.choke { e.choke_spec(&name, &source).map(fit::Spec::CmChoke) } else { e.bead_spec(&name, &source).map(fit::Spec::Bead) };
        e.result = Some(spec.and_then(|s| fit::fit(&s)));
        e.message = None;
    }

    /// The example of a bead or a choke put in and made (`--form-bead-example`, `--form-choke-example`).
    pub fn emi_example_and_make(&mut self, choke: bool) {
        // the form stands on the row of the part (its preset and this template), as a click on it gives
        if self.quick != Some("emi_box") {
            self.start_row(if choke { "cmchoke" } else { "bead" });
            self.emi.row_seen = self.row_id;
        }
        if self.name.trim().is_empty() {
            self.name = if choke { "DLW21SN900SQ2_2" } else { "BLM18PG221SN1_2" }.into();
        }
        self.emi = if choke { EmiInput::choke_example() } else { EmiInput::bead_example() };
        self.emi_pins();
        self.emi_make();
    }

    /// The symbol, pins and letter of a bead (2 leads, the coil's symbol, FB) or a choke (A1・A2・B1・B2, the choke's symbol).
    pub fn emi_pins(&mut self) {
        if self.emi.choke {
            self.glyph = "cmchoke".into();
            self.prefix = "L".into();
            self.pins_text = "1 A1 left\n2 A2 right\n4 B1 left\n3 B2 right".into();
        } else {
            self.glyph = "inductor".into();
            self.prefix = "FB".into();
            self.pins_text = "1 1 left\n2 2 right".into();
        }
    }

    pub fn emi_apply(&mut self) -> Result<String, String> {
        let Some(Ok(f)) = self.emi.result.clone() else { return Err("モデルができていません".into()) };
        self.linear_apply(&f, if self.emi.choke { CHOKE_ROLES } else { BEAD_ROLES })
    }

    /// A chart saved as SVG read into the curve box (`dm`: a choke's differential box).
    pub fn emi_read_svg(&mut self, path: &std::path::Path, dm: bool) {
        let r = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display())).and_then(|t| datasheet::zf_chart::read(&t));
        self.emi.message = Some(match r {
            Ok(c) => {
                let m = self.emi.fill_from_chart(&c, dm);
                self.emi.chart = Some(c);
                match m {
                    Ok(m) => (true, m),
                    Err(e) => (false, e),
                }
            }
            Err(e) => (false, e),
        });
    }

    /// R and X of the last chart swapped (the guess was wrong) and the bead's box read again.
    fn emi_swap_r_x(&mut self) {
        let Some(mut c) = self.emi.chart.take() else { return };
        for k in c.curves.iter_mut() {
            k.role = match k.role {
                Role::R => Role::X,
                Role::X => Role::R,
                r => r,
            };
        }
        let m = self.emi.fill_from_chart(&c, false);
        self.emi.chart = Some(c);
        self.emi.message = Some(match m {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        });
    }

    // ---- the series table (beads) ----

    /// A new series table with what holds for the BLM18 series as its starting values (size, land, the frequencies),
    /// the maker and the series' name blank.
    fn emi_series_new(&mut self) {
        let mut s = bead::Series::bundled().into_iter().next().unwrap_or_default();
        s.rows.clear();
        s.maker.clear();
        s.series.clear();
        s.feature.clear();
        s.use_.clear();
        s.url.clear();
        s.source = "製品ページの仕様の表とインピーダンスの周波数特性の図 (|Z|・R)".into();
        s.reading = "製品ページの図 (SVG) を部品作成の「製品ページの図を読む」で読んだ".into();
        s.checked.clear();
        s.freqs_mhz.clear();
        self.emi.series = Some(s);
        self.emi.series_msg = Some((true, "新しい表を作りました。上の欄に 1 つめの値を入れ、「いまの欄を行に足す」を押します".into()));
    }

    /// The form's boxes as a row of the table (a row of the same name is replaced). The first row sets the table's
    /// frequencies to its curve's.
    pub fn emi_series_add(&mut self) -> Result<String, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("部品名 (型番) を入れてください".into());
        }
        let e = &self.emi;
        let lines = curve_lines("曲線", &e.curve)?;
        if lines.iter().any(|l| l.2.is_none()) {
            return Err("シリーズの表には |Z| と R の両方の曲線が要ります (曲線の欄を「MHz |Z| R」の 3 つの数で)".into());
        }
        let z100 = num("100 MHz の |Z|", &e.z100)?;
        let (rdc, i85, i125, tol) = (num("直流抵抗", &e.rdc)?, opt("定格電流 (85 ℃)", &e.i85)?, opt("定格電流 (125 ℃)", &e.i125)?, e.tol.trim().to_string());
        let s = self.emi.series.as_mut().ok_or("先にシリーズの表を開くか、新しく作ってください")?;
        if s.freqs_mhz.is_empty() || s.rows.is_empty() {
            s.freqs_mhz = lines.iter().map(|l| l.0).collect();
        }
        let z: Vec<(f64, f64)> = lines.iter().map(|l| (l.0 * 1e6, l.1)).collect();
        let r: Vec<(f64, f64)> = lines.iter().map(|l| (l.0 * 1e6, l.2.unwrap_or(0.0))).collect();
        let row = s.row_from_curves(&name, z100, if tol.is_empty() { "±25 %" } else { &tol }, rdc, i85, i125, &z, &r)?;
        let replaced = s.rows.iter().position(|x| x.part == name);
        match replaced {
            Some(i) => s.rows[i] = row,
            None => s.rows.push(row),
        }
        s.rows.sort_by(|a, b| a.z.total_cmp(&b.z));
        Ok(if replaced.is_some() { format!("{name} の行を置き換えました ({} 行)", s.rows.len()) } else { format!("{name} を足しました ({} 行)", s.rows.len()) })
    }

    /// A row of the table into the form's boxes.
    fn emi_series_fill(&mut self, part: &str) {
        let Some(s) = &self.emi.series else { return };
        let Some(r) = s.rows.iter().find(|r| r.part == part).cloned() else { return };
        let curve = s.freqs_mhz.iter().zip(r.zc.iter().zip(&r.rc)).map(|(f, (z, x))| format!("{} {} {}", g(*f), g(*z), g(*x))).collect::<Vec<_>>().join("\n");
        self.name = r.part.clone();
        let sections = s.sections.max(1).to_string();
        self.emi = EmiInput { curve, rdc: g(r.rdc), i85: r.i85.map(g).unwrap_or_default(), i125: r.i125.map(g).unwrap_or_default(), z100: g(r.z), tol: r.tol.clone(), sections, series: self.emi.series.take(), ..Default::default() };
        self.emi_make();
    }

    /// Every row of the table made into a part (handed to the editor to save).
    pub fn emi_series_make_all(&mut self) {
        let Some(s) = &self.emi.series else { return };
        let (mut parts, mut errors) = (vec![], vec![]);
        for r in &s.rows {
            match bead::make_in(s, r) {
                Ok(p) => parts.push(p),
                Err(e) => errors.push(e),
            }
        }
        let mut m = format!("{} 個を作ってライブラリに保存します: {}", parts.len(), parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("、"));
        if !errors.is_empty() {
            m += &format!(" (作れなかったもの: {})", errors.join(" / "));
        }
        self.emi.series_msg = Some((errors.is_empty() && !parts.is_empty(), m));
        self.batch = parts;
    }

    fn emi_series_ui(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(i18n::tr("値違いをまとめて作る (シリーズの表)")).id_salt("emi_series").default_open(self.emi.series.is_some()).show(ui, |ui| {
            crate::icons::help_small(
                ui,
                "同じシリーズのビーズを 1 つの表にして、まとめて部品にします",
                "同じシリーズ (形・ランドが同じで値だけ違う) のビーズを、1 値 = 1 行の表にします。上の欄に 1 つずつ値を入れて (製品ページの図を読むと速い)「いまの欄を行に足す」を押し、最後に「全部を部品にする」でライブラリに保存します。表は *.bead.json に保存でき、同梱の BLM18PG・BLM18AG と同じ形です (開いて値を足すこともできます)",
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button(i18n::tr("新しい表")).on_hover_text(i18n::tr("空の表を作ります。形とランドの初めの値は 0603 (1608) のビーズです")).clicked() {
                    self.emi_series_new();
                }
                for s in bead::Series::bundled() {
                    if ui.button(i18n::trf!("同梱の {} を開く", s.series)).on_hover_text(i18n::tr("同梱のシリーズの表を開きます。行をフォームに入れて中身を見たり、写して別の表の元にしたりできます")).clicked() {
                        self.emi.series_msg = Some((true, format!("{} の表を開きました ({} 行)", s.series, s.rows.len())));
                        self.emi.series = Some(s);
                    }
                }
                if ui.button(i18n::tr("表を開く…")).on_hover_text(i18n::tr("保存したシリーズの表 (*.bead.json) を開きます")).clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("bead", &["json"]).pick_file()
                {
                    let r = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| bead::Series::from_text(&t));
                    self.emi.series_msg = Some(match r {
                        Ok(s) => {
                            let m = format!("{} を開きました ({} 行)", p.display(), s.rows.len());
                            self.emi.series = Some(s);
                            (true, m)
                        }
                        Err(e) => (false, e),
                    });
                }
            });
            if let Some((ok, m)) = &self.emi.series_msg {
                ui.colored_label(if *ok { crate::theme::ok() } else { crate::theme::warn() }, egui::RichText::new(m).small());
            }
            let Some(s) = self.emi.series.as_mut() else { return };
            egui::Grid::new("emi_series_common").num_columns(2).show(ui, |ui| {
                let text = |ui: &mut egui::Ui, label: &str, tip: &str, v: &mut String, hint: &str| {
                    ui.label(i18n::tr_dyn(label)).on_hover_text(i18n::tr_dyn(tip));
                    ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(220.0));
                    ui.end_row();
                };
                text(ui, i18n::tr("メーカー・シリーズ"), i18n::tr("部品の説明に入ります"), &mut s.maker, "Murata");
                text(ui, "", i18n::tr("シリーズの名前 (BLM18PG など)"), &mut s.series, "BLM18PG");
                text(ui, i18n::tr("用途"), i18n::tr("説明に入る用途 (電源ライン用 など)"), &mut s.feature, i18n::tr("電源ライン用"));
                text(ui, i18n::tr("大きさ・フットプリント名"), i18n::tr("説明に入る大きさ (0603 (1608)) と、基板のフットプリントの名前"), &mut s.size, "0603 (1608)");
                text(ui, "", i18n::tr("フットプリントの名前"), &mut s.footprint, "FB_0603_Murata");
                text(ui, i18n::tr("製品ページ"), i18n::tr("{part} が型番に置き換わります (部品のデータシートの欄に入ります)"), &mut s.url, "https://…?partno={part}");
                ui.label(i18n::tr("ランド (中心・幅・高さ) と本体 [mm]")).on_hover_text(i18n::tr("ランドの中心の位置 (部品の中心から) と大きさ、本体の長さ・幅・高さ。データシートの推奨ランドの図から"));
                ui.horizontal(|ui| {
                    for v in [&mut s.pad.x, &mut s.pad.w, &mut s.pad.h, &mut s.body.l, &mut s.body.w, &mut s.body.h] {
                        ui.add(egui::DragValue::new(v).speed(0.05).range(0.0..=50.0).max_decimals(3));
                    }
                });
                ui.end_row();
            });
            let mut fill = None;
            let mut remove = None;
            egui::ScrollArea::vertical().id_salt("emi_series_rows").max_height(200.0).show(ui, |ui| {
                egui::Grid::new("emi_series_grid").striped(true).num_columns(6).show(ui, |ui| {
                    for h in ["型番", "|Z| (100 MHz)", "直流抵抗", "定格電流", "", ""] {
                        ui.label(egui::RichText::new(i18n::tr(h)).small().strong());
                    }
                    ui.end_row();
                    for r in &s.rows {
                        ui.label(&r.part);
                        ui.label(format!("{} Ω", g(r.z)));
                        ui.label(format!("{} Ω", g(r.rdc)));
                        ui.label(r.i85.or(r.i125).map_or("-".into(), |i| format!("{} A", g(i))));
                        if ui.small_button(i18n::tr("フォームへ")).on_hover_text(i18n::tr("この行の値と曲線を上の欄に入れ、モデルを作ってずれを見ます")).clicked() {
                            fill = Some(r.part.clone());
                        }
                        if ui.small_button(i18n::tr("消す")).on_hover_text(i18n::tr("この行を表から消します")).clicked() {
                            remove = Some(r.part.clone());
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(p) = remove {
                s.rows.retain(|r| r.part != p);
            }
            let n = s.rows.len();
            ui.horizontal_wrapped(|ui| {
                if ui.button(i18n::tr("いまの欄を行に足す")).on_hover_text(i18n::tr("部品名・100 MHz の |Z|・直流抵抗・定格電流と、|Z| と R の曲線を 1 行にします。同じ型番の行は置き換えます")).clicked() {
                    let m = self.emi_series_add();
                    self.emi.series_msg = Some(match m {
                        Ok(m) => (true, m),
                        Err(e) => (false, e),
                    });
                }
                let none = (n == 0).then_some("表に行がありません");
                if crate::widgets::unless(ui, none, egui::Button::new(i18n::tr("表を保存…"))).on_hover_text(i18n::tr("表を *.bead.json に保存します (あとで開いて値を足せます)")).clicked() {
                    let s = self.emi.series.as_ref().unwrap();
                    let file = format!("{}.bead.json", if s.series.trim().is_empty() { "beads" } else { s.series.trim() });
                    if let Some(p) = rfd::FileDialog::new().add_filter("bead", &["json"]).set_file_name(file).save_file() {
                        self.emi.series_msg = Some(match std::fs::write(&p, s.to_text()) {
                            Ok(()) => (true, format!("{} に保存しました", p.display())),
                            Err(e) => (false, e.to_string()),
                        });
                    }
                }
                if crate::widgets::unless(ui, none, egui::Button::new(i18n::trf!("全部を部品にする ({n} 個)"))).on_hover_text(i18n::tr("表の全部の行を、曲線に合わせたモデルと、表の共通の形・ランドで部品にして、ライブラリに保存します")).clicked() {
                    self.emi_series_make_all();
                }
            });
            if let Some(p) = fill {
                self.emi_series_fill(&p);
            }
        });
    }

    pub(super) fn emi_ui(&mut self, ui: &mut egui::Ui) {
        // a choke's row of "作る部品" starts the box as a choke
        if self.row_id != self.emi.row_seen {
            self.emi.row_seen = self.row_id;
            if let Some(id @ ("cmchoke" | "bead")) = self.row_id {
                self.emi.choke = id == "cmchoke";
                self.emi_pins();
            }
        }
        crate::icons::help_small(
            ui,
            "インピーダンスの曲線から",
            "データシートや製品ページの「インピーダンスの周波数特性」の曲線の点を入れると、L‖R‖C の段を直列にした等価回路を曲線に合わせます (同梱の BLM18PG・DLW21SN と同じ作り)。製品ページの図をブラウザで SVG として保存すれば、「製品ページの図を読む」で点を自動で読みます",
        );
        ui.horizontal_wrapped(|ui| {
            if ui.radio_value(&mut self.emi.choke, false, i18n::tr("フェライトビーズ")).on_hover_text(i18n::tr("2 端子。|Z| と抵抗分 R の曲線から")).clicked()
                | ui.radio_value(&mut self.emi.choke, true, i18n::tr("コモンモードチョーク")).on_hover_text(i18n::tr("4 端子 (巻線 2 つ)。コモンモードとディファレンシャルモードの曲線から")).clicked()
            {
                self.emi.result = None;
            }
            let choke = self.emi.choke;
            if ui.button(if choke { i18n::tr("DLW21SN900SQ2 の例を入れる") } else { i18n::tr("BLM18PG221SN1 の例を入れる") }).on_hover_text(i18n::tr("同梱の部品と同じ値と曲線を入れて、モデルを作ります")).clicked() {
                self.emi_example_and_make(choke);
            }
            if ui.button(if choke { i18n::tr("ピンを A1・A2・B1・B2 にする") } else { i18n::tr("ピンを 2 端子にする") }).on_hover_text(i18n::tr("記号・ピン・部品番号の文字 (FB・L) を、この部品のものにします (番号はデータシートの図に合わせて「③ ピン」で直してください)")).clicked() {
                self.emi_pins();
            }
        });
        let choke = self.emi.choke;
        let e = &mut self.emi;
        egui::Grid::new("emi_inputs").num_columns(2).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, label: &str, tip: &str, fields: Vec<(&mut String, &str, f32)>| {
                ui.label(i18n::tr_dyn(label)).on_hover_text(i18n::tr_dyn(tip));
                ui.horizontal(|ui| {
                    for (f, hint, w) in fields {
                        ui.add(egui::TextEdit::singleline(f).hint_text(hint).desired_width(w));
                    }
                });
                ui.end_row();
            };
            row(ui, if choke { "直流抵抗 [Ω] (巻線 1 つ)" } else { "直流抵抗 [Ω]" }, "表の DC Resistance の最大", vec![(&mut e.rdc, "0.1", 60.0)]);
            row(ui, "定格電流 [A] 85 ℃・125 ℃", "表の Rated Current。片方だけの表なら片方だけ", vec![(&mut e.i85, "1.4", 50.0), (&mut e.i125, "1", 50.0)]);
            row(ui, "100 MHz の |Z| [Ω]・許容差", "表の Impedance (at 100MHz) と、その許容差の書き方 (比べるだけ)", vec![(&mut e.z100, "220", 50.0), (&mut e.tol, "±25 %", 60.0)]);
            if choke {
                row(ui, "段の数: コモン・ディファレンシャル", "曲線に合わせる L‖R‖C の段の数 (1〜4)。山が 1 つなら 1、肩があれば 2", vec![(&mut e.sections, "1", 30.0), (&mut e.dm_sections, "1", 30.0)]);
            } else {
                row(ui, "段の数", "曲線に合わせる L‖R‖C の段の数 (1〜4)。同梱のビーズは 3", vec![(&mut e.sections, "3", 30.0)]);
            }
        });
        let label = if choke { i18n::tr("コモンモードの曲線 (1 行に「MHz |Z|」)") } else { i18n::tr("曲線 (1 行に「MHz |Z| R」。R は省略可)") };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(label).small());
            if ui.small_button(i18n::tr("製品ページの図を読む…")).on_hover_text(i18n::tr("製品ページのインピーダンスの図をブラウザで SVG として保存したファイルから、|Z| (と R) の曲線を読みます。軸は目盛りの数から、曲線は線の色で分けます")).clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).pick_file()
            {
                self.emi_read_svg(&p, false);
            }
            if !choke && self.emi.chart.as_ref().is_some_and(|c| c.curve(Role::X).is_some()) && ui.small_button(i18n::tr("R と X を入れ替える")).on_hover_text(i18n::tr("読んだ図の R と X の曲線を取り違えていたら、入れ替えて読み直します")).clicked() {
                self.emi_swap_r_x();
            }
        });
        ui.add(egui::TextEdit::multiline(&mut self.emi.curve).desired_rows(4).desired_width(260.0).hint_text("100 230 210"));
        if choke {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(i18n::tr("ディファレンシャルモードの曲線 (「MHz |Z|」か「MHz dB」)")).small());
                if ui.small_button(i18n::tr("製品ページの図を読む…")).on_hover_text(i18n::tr("ディファレンシャルモードの |Z| の図を SVG から読みます")).clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).pick_file()
                {
                    self.emi_read_svg(&p, true);
                }
            });
            ui.add(egui::TextEdit::multiline(&mut self.emi.dm_curve).desired_rows(3).desired_width(260.0).hint_text("300 -0.13"));
            let e = &mut self.emi;
            ui.horizontal(|ui| {
                ui.label(i18n::tr("S21 のポートの Ω")).on_hover_text(i18n::tr("ディファレンシャルモードの曲線が S21 (通過の dB、負の数) のとき、そのポートのインピーダンス (差動の Sdd21 は 100)。|Z| の曲線なら空に"));
                ui.add(egui::TextEdit::singleline(&mut e.dm_ref).desired_width(50.0).hint_text("100"));
                ui.checkbox(&mut e.between_lines, i18n::tr("電源用 (線の間の容量)")).on_hover_text(i18n::tr("トロイダルの電源用チョーク: ディファレンシャルモードの共振を 2 本の線の間の容量として入れます (|Z| の曲線と段 1 つで)"));
            });
        }
        ui.horizontal(|ui| {
            if ui.button(i18n::tr("モデルを作ってずれを見る")).on_hover_text(i18n::tr("曲線に等価回路を合わせ、曲線の点とモデルの値を並べます")).clicked() {
                self.emi_make();
            }
            if matches!(self.emi.result, Some(Ok(_))) && ui.button(i18n::tr("「② シミュレーション」に入れる")).on_hover_text(i18n::tr("作ったモデルと注記を、シミュレーションのタブに入れます。ピンは名前で探します")).clicked() {
                let m = self.emi_apply();
                self.emi.message = Some(match m {
                    Ok(m) => (true, m),
                    Err(e) => (false, e),
                });
            }
        });
        if let Some(Ok(f)) = &self.emi.result {
            super::mosfet::fit_table(ui, "emi_rows", f);
        }
        Self::result_box(ui, &self.emi.result, &self.emi.message);
        if !choke {
            self.emi_series_ui(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bead example makes the bundled BLM18PG221SN1's model; the choke example DLW21SN900SQ2's; each goes into ② by
    /// its pins' names.
    #[test]
    fn the_examples_make_the_bundled_models() {
        for (choke, bundled) in [(false, "BLM18PG221SN1"), (true, "DLW21SN900SQ2")] {
            let mut f = PartForm { name: bundled.into(), ..Default::default() };
            f.emi_example_and_make(choke);
            let made = f.emi.result.clone().unwrap().unwrap();
            let def: PartDef = serde_json::from_str(part_lib::EXAMPLES.iter().find(|e| e.0 == bundled).unwrap().1).unwrap();
            let text = def.sim.unwrap().text;
            // the same sections (the numbers may differ in their last digits on another system)
            assert_eq!(made.text.lines().count(), text.lines().count(), "{bundled}:\n{}\n{text}", made.text);
            assert!(made.rows.iter().filter(|r| !r.compare_only).all(|r| r.error_pct().abs() < 30.0), "{bundled}");
            f.emi_apply().unwrap_or_else(|e| panic!("{bundled}: {e}"));
            let sim = f.to_def().unwrap().sim.unwrap();
            assert_eq!(sim.pins, if choke { vec!["1", "2", "4", "3"] } else { vec!["1", "2"] }, "{bundled}");
        }
    }

    /// A curve box reads "MHz |Z| R" lines and says which line it cannot read.
    #[test]
    fn curve_lines_read_and_complain() {
        assert_eq!(curve_lines("曲線", "1 10.9 1.03\n# note\n100MHz, 231").unwrap(), vec![(1.0, 10.9, Some(1.03)), (100.0, 231.0, None)]);
        assert!(curve_lines("曲線", "1 10\nabc").unwrap_err().contains("2 行目"));
    }

    /// A series made in the form: two rows added from the form's boxes (the second at other frequencies, read at the first
    /// one's), saved as text that reads back, and both made into parts.
    #[test]
    fn a_series_table_is_made_from_the_form() {
        let mut f = PartForm::default();
        f.emi_series_new();
        f.name = "TEST18PG221".into();
        f.emi = EmiInput { series: f.emi.series.take(), ..EmiInput::bead_example() };
        assert!(f.emi_series_add().unwrap().contains("足しました"));
        // a second value, its curve at 1-2-5 steps: read at the table's frequencies
        let curve: Vec<String> = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0].iter().map(|m| format!("{m} {} {}", 100.0 * (m / 100f64).powf(0.3), 80.0 * (m / 100f64).powf(0.3))).collect();
        f.name = "TEST18PG101".into();
        f.emi.curve = curve.join("\n");
        f.emi.z100 = "100".into();
        f.emi_series_add().unwrap();
        let s = f.emi.series.clone().unwrap();
        assert_eq!(s.rows.iter().map(|r| r.part.as_str()).collect::<Vec<_>>(), vec!["TEST18PG101", "TEST18PG221"]);
        assert_eq!(s.rows[0].zc[s.freqs_mhz.iter().position(|m| *m == 100.0).unwrap()], 100.0);
        // the text reads back
        let back = bead::Series::from_text(&s.to_text()).unwrap();
        assert_eq!(back.rows.len(), 2);
        f.emi_series_make_all();
        assert_eq!(f.batch.len(), 2, "{:?}", f.emi.series_msg);
        assert_eq!(f.batch[1].prefix, "FB");
        // a curve that stops short of the table's span is refused
        f.name = "SHORT".into();
        f.emi.curve = "10 10 5\n100 100 50\n1000 50 20".into();
        assert!(f.emi_series_add().unwrap_err().contains("届きません"));
    }
}
