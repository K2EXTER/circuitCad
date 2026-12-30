//! M3: where in the open PDF a row of the report card comes from. Looked up from the row itself, not from how the value got into its
//! box: the row of the electrical characteristics table that prints the same value, else the graph whose points were taken into the
//! field, else the row (or the graph) of that quantity, said as such.

use super::graph_reader::Dest;
use super::measure_model::ReportRow;
use super::*;
use datasheet::figures::Curve;
use datasheet::spec_table::SpecValue;
use std::collections::HashMap;

/// How well the page answers for the value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Found {
    /// The table prints this value.
    Value,
    /// Read off this graph.
    Graph,
    /// The row or the graph of this quantity; the value itself is not printed there as it is (worked out, or typed from elsewhere).
    Near,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetPage {
    /// From 0.
    pub page: usize,
    pub found: Found,
    /// The symbol and the conditions of the table's row, or the graph's name.
    pub text: String,
}

/// The points taken off a graph into a field, and the PDF they are of.
#[derive(Clone, Debug)]
pub struct GraphRead {
    pub dest: Dest,
    pub points: Vec<(f64, f64)>,
    pub page: usize,
    pub path: std::path::PathBuf,
}

/// The symbols a data sheet's table gives a row of the card under.
const SYMBOLS: &[(&str, &[&str])] = &[
    ("VF", &["VF", "VFM"]),
    ("クランプ VF", &["VF"]),
    ("IR", &["IR", "IRM", "IRRM"]),
    ("CJ", &["CJ", "CT", "CD"]),
    ("VZ", &["VZ"]),
    ("ZZT", &["ZZT"]),
    ("Zzt", &["ZZT"]),
    ("ZZK", &["ZZK"]),
    ("VBR", &["V(BR)", "VBR"]),
    ("VC", &["VC", "VCL"]),
    ("VGS(th)", &["VGS(th)", "Vth", "VGS(TO)"]),
    ("RDS(on)", &["RDS(on)"]),
    ("Ciss", &["Ciss"]),
    ("Crss", &["Crss"]),
    ("gFS", &["gFS", "Yfs"]),
    ("VSD", &["VSD"]),
    ("hFE", &["hFE"]),
    ("VBE", &["VBE(on)", "VBE"]),
    ("VBE(sat)", &["VBE(sat)"]),
    ("VCE(sat)", &["VCE(sat)"]),
    ("Cobo", &["Cobo", "Cob", "Ccb"]),
    ("Cob", &["Cob", "Cobo"]),
    ("Cibo", &["Cibo", "Cib", "Ceb"]),
    ("Cib", &["Cib", "Cibo"]),
    ("CTR", &["CTR"]),
    ("IC", &["IC", "CTR"]),
    ("Ira", &["Ira", "IL", "Iph", "IP"]),
    ("Ik", &["Ik", "Isc"]),
    ("Vo", &["Vo", "Voc"]),
    ("TKVo", &["TKVo", "TCVo"]),
    ("Iro", &["Iro", "Idark", "ID"]),
    ("CD", &["CD", "Cj", "CT"]),
    ("VOL", &["VOL", "VSAT"]),
    ("応答時間", &["tRESP", "Response"]),
    ("fSW", &["fSW"]),
    ("PSRR", &["PSRR", "RR", "Ripple"]),
    // the measured tables
    ("開ループ利得", &["AVO", "AVOL", "AOL", "AVD", "AV"]),
    ("GBW", &["GBW", "GBP", "GBWP", "B1", "UGBW"]),
    ("位相余裕", &["ΦM", "φM", "PM", "θM"]),
    ("スルーレート", &["SR", "SR+"]),
    ("入力オフセット電圧", &["VOS", "VIO", "VOFFSET"]),
    ("入力バイアス電流", &["IB", "IIB"]),
    ("電源電流 (1 回路)", &["ISY", "IQ", "ICC", "IDD", "ISUPPLY"]),
    ("出力の短絡電流", &["ISC"]),
    ("入力換算の雑音", &["en", "Vn"]),
    ("出力電圧", &["VO", "VOUT", "Output"]),
    ("基準電圧", &["VREF", "Reference"]),
    ("ライン・レギュレーション", &["ΔVO(ΔVI)", "Regline", "Line"]),
    ("ロード・レギュレーション", &["ΔVO(ΔIL)", "Regload", "Load"]),
    ("グラウンド電流", &["IB", "IQ", "IGND", "Quiescent", "Ground", "Bias"]),
    ("ADJ の電流", &["IADJ", "Adjustment", "Adjust"]),
    ("ドロップアウト", &["VI-VO", "VDO", "VDROP", "Dropout"]),
    ("電流制限", &["ISC", "Ipk", "Imax", "ILIM", "ICL", "Internal"]),
    ("リップル除去", &["RR", "PSRR", "Ripple"]),
    ("電源電流", &["IQ", "ICC", "Quiescent"]),
    ("短絡電流", &["ISC"]),
    ("TEMP ピンの電圧", &["VTEMP", "Voltage"]),
    ("出力雑音", &["en", "Vn", "Noise"]),
    ("SET の電流", &["ISET", "SET"]),
    ("SET の電流のライン・レギュレーション", &["Line"]),
    ("GND の電流", &["IQ", "IGND", "GND", "Quiescent"]),
    ("止めたときの電流", &["ISHDN", "ISD", "Quiescent", "Shutdown"]),
    ("ILIM ピンの制限", &["ILIM", "Programmable"]),
    ("EN のしきい値", &["VEN", "EN/UV", "VEN(R)"]),
    ("FB の電圧", &["VFB", "VREF"]),
    ("周波数", &["fSW", "fOSC"]),
    ("上側のオン抵抗", &["RDSON_HS", "RDS(on)", "RDSON"]),
    ("下側のオン抵抗", &["RDSON_LS", "RDS(on)", "RDSON"]),
    ("上側の電流制限", &["IHS_LIMIT", "ILIM", "ILIMIT"]),
    ("動作中の電源電流", &["IQ", "Quiescent"]),
    ("SS ピンの電流", &["ISS"]),
];

/// The symbols of an item: its own entry, else the longest one its name begins with ("ドロップアウト (0.5 A)").
fn symbols(item: &str) -> &'static [&'static str] {
    let own = SYMBOLS.iter().find(|s| s.0 == item);
    let begins = |s: &&(&str, &[&str])| item.strip_prefix(s.0).is_some_and(|rest| rest.starts_with(' '));
    own.or_else(|| SYMBOLS.iter().filter(begins).max_by_key(|s| s.0.len())).map_or(&[], |s| s.1)
}

/// The field whose graph gives a row, by its section and item.
fn dest(section: &str, item: &str) -> Option<Dest> {
    Some(match (section, item) {
        ("ダイオード", "VF") => Dest::DiodeForward,
        ("ダイオード", "CJ") => Dest::DiodeCap,
        ("トランジスタ", "hFE") => Dest::BjtHfe,
        ("トランジスタ", "VBE") => Dest::BjtVbeOn,
        ("トランジスタ", "VBE(sat)") => Dest::BjtVbeSat,
        ("トランジスタ", "VCE(sat)") => Dest::BjtVceSat,
        ("トランジスタ", "Cobo") => Dest::BjtCobo,
        ("トランジスタ", "Cibo") => Dest::BjtCibo,
        ("ダーリントン", "hFE") => Dest::DarlHfe,
        ("ダーリントン", "VBE") => Dest::DarlVbeOn,
        ("ダーリントン", "VBE(sat)") => Dest::DarlVbeSat,
        ("ダーリントン", "VCE(sat)") => Dest::DarlVceSat,
        ("フォトカプラ", "VF") => Dest::OptoLed,
        ("フォトカプラ", "CTR") => Dest::OptoCtr,
        ("フォトダイオード", "Ira") => Dest::PdLight,
        ("フォトダイオード", "CD") => Dest::PdCap,
        (s, i) if s.starts_with("レギュレータ") && i.starts_with("ドロップアウト") => Dest::RegDropout,
        (s, "リップル除去") if s.starts_with("レギュレータ") => Dest::RegRipple,
        _ => return None,
    })
}

fn same(a: f64, b: f64, tolerance: f64) -> bool {
    a.is_finite() && b != 0.0 && (a.abs() / b.abs() - 1.0).abs() < tolerance
}

/// Whether a number a table prints is the value of a row: in SI by its unit, as printed when the row's unit is no SI one (dB,
/// ppm/V) or the table's was not read, a slew rate per µs, or a gain as V/mV for a value in dB.
fn prints(v: &SpecValue, x: Option<f64>, row: &ReportRow) -> bool {
    let Some(x) = x else { return false };
    let unit = v.unit.as_deref();
    let form = match (row.unit.as_str(), unit) {
        ("V/s", _) => x * 1e6,
        ("dB", Some("V/mV")) => 20.0 * (x.abs() * 1e3).log10(),
        ("dB", Some("V/V")) => 20.0 * x.abs().log10(),
        (u, _) if u == "dB" || u.starts_with(" ppm") => x,
        _ => unit.and_then(datasheet::spec_table::prefix).map_or(x, |k| x * k),
    };
    same(form, row.datasheet, 0.005)
}

/// The page of a row among the table rows of its symbols and the graphs read; `drawn`: the graph of its quantity, by the caption.
fn page_of(row: &ReportRow, tables: &[SpecValue], graphs: &[&GraphRead], drawn: Option<(usize, String)>) -> Option<SheetPage> {
    let at = |v: &SpecValue, found: Found| SheetPage { page: v.page, found, text: format!("{} {}", v.symbol, v.conditions.trim()).trim().to_string() };
    let typ = tables.iter().find(|v| prints(v, v.typ, row));
    if let Some(v) = typ.or_else(|| tables.iter().find(|v| prints(v, v.min, row) || prints(v, v.max, row))) {
        return Some(at(v, Found::Value));
    }
    if let Some(g) = dest(row.section, &row.item).and_then(|d| graphs.iter().find(|g| g.dest == d)) {
        // (a regulator's value is worked out from the curve, the others are its points)
        let from_curve = matches!(g.dest, Dest::RegDropout | Dest::RegRipple) || g.points.iter().any(|p| same(p.1, row.datasheet, 0.01));
        if from_curve {
            return Some(SheetPage { page: g.page, found: Found::Graph, text: i18n::tr(g.dest.curve_name()).to_string() });
        }
    }
    let near = tables.iter().find(|v| v.typ.is_some()).or(tables.first()).map(|v| at(v, Found::Near));
    near.or_else(|| drawn.map(|(page, text)| SheetPage { page, found: Found::Near, text }))
}

/// What the pages were looked up for: the PDF, the part, the rows, and the graphs read (their pages and points).
type Key = (std::path::PathBuf, String, Vec<(&'static str, String, u64)>, Vec<(usize, usize)>);

/// The pages of the card's rows, kept until the rows or the PDF change.
#[derive(Default)]
pub struct PageCache {
    key: Option<Key>,
    pages: Vec<Option<SheetPage>>,
}

impl PartForm {
    /// Notes a graph whose points were put in a field.
    pub(super) fn note_graph(&mut self, dest: Dest, points: &[(f64, f64)], page: usize) {
        if let Some(path) = self.sheet.path().map(std::path::Path::to_path_buf) {
            self.graphs_read.retain(|g| g.dest != dest);
            self.graphs_read.push(GraphRead { dest, points: points.to_vec(), page, path });
        }
    }

    /// The page of each row of the card in the open PDF (none without a PDF).
    pub(super) fn sheet_pages(&mut self, rows: &[ReportRow]) -> Vec<Option<SheetPage>> {
        let Some(path) = self.sheet.path().filter(|_| self.sheet.has_doc()).map(std::path::Path::to_path_buf) else {
            return vec![None; rows.len()];
        };
        let name = self.name.trim().to_string();
        let key: Key = (path, name, rows.iter().map(|r| (r.section, r.item.clone(), r.datasheet.to_bits())).collect(), self.graphs_read.iter().map(|g| (g.page, g.points.len())).collect());
        if self.page_cache.key.as_ref() != Some(&key) {
            let ripple = if rows.iter().any(|r| r.item == "PSRR") { self.sheet.figure_of(Curve::Ripple) } else { None };
            let mut read: HashMap<&'static str, Vec<SpecValue>> = HashMap::new();
            let graphs: Vec<&GraphRead> = self.graphs_read.iter().filter(|g| g.path == key.0).collect();
            let pages = rows
                .iter()
                .map(|r| {
                    let tables: Vec<SpecValue> = symbols(&r.item).iter().flat_map(|s| read.entry(s).or_insert_with(|| self.sheet.spec_values_for(s, &key.1)).clone()).collect();
                    page_of(r, &tables, &graphs, ripple.clone().filter(|_| r.item == "PSRR"))
                })
                .collect();
            self.page_cache = PageCache { key: Some(key), pages };
        }
        self.page_cache.pages.clone()
    }

    /// The button of a row's page: opens it in the data sheet window.
    pub(super) fn page_button(&mut self, ui: &mut egui::Ui, p: Option<&SheetPage>) {
        let Some(p) = p else {
            ui.label("");
            return;
        };
        let n = p.page + 1;
        let (text, color, what) = match p.found {
            Found::Value => (format!("p.{n}"), crate::theme::ok(), i18n::trf!("p.{} の表の「{}」の行に、この値があります", n, p.text)),
            Found::Graph => (format!("p.{n}"), crate::theme::ok(), i18n::trf!("p.{} の{}の図から読んだ値です", n, p.text)),
            Found::Near => (format!("p.{n}?"), ui.visuals().weak_text_color(), i18n::trf!("p.{} に「{}」がありますが、この値そのものは表に見つかりません (計算した値か、図や別の所の値)", n, p.text)),
        };
        let tip = format!("{what}\n{}", i18n::tr("押すと、データシートの窓でそのページを開きます"));
        if ui.add(egui::Button::new(egui::RichText::new(text).small().color(color)).frame(false)).on_hover_text(tip).clicked() {
            self.sheet.go_to_page(p.page);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(section: &'static str, item: &str, datasheet: f64, unit: &str) -> ReportRow {
        ReportRow { section, item: item.into(), condition: String::new(), datasheet, model: datasheet, unit: unit.into(), compare_only: false }
    }

    fn spec(page: usize, symbol: &str, typ: f64, unit: &str) -> SpecValue {
        SpecValue { page, symbol: symbol.into(), conditions: "TA = 25°C".into(), min: None, typ: Some(typ), max: None, unit: Some(unit.into()), rect: datasheet::Rect { x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0 } }
    }

    #[test]
    fn the_table_that_prints_the_value_wins_over_the_first_of_its_symbol() {
        let t = [spec(3, "IQ", 1.0, "mA"), spec(6, "IQ", 12.0, "µA")];
        let p = page_of(&row("降圧 DC-DC (測った値)", "動作中の電源電流", 12e-6, "A"), &t, &[], None).unwrap();
        assert_eq!((p.page, p.found), (6, Found::Value));
        // worked out from the table: the row of the symbol, said so
        let p = page_of(&row("降圧 DC-DC (測った値)", "動作中の電源電流", 5e-6, "A"), &t, &[], None).unwrap();
        assert_eq!((p.page, p.found), (3, Found::Near));
        // a gain in V/mV for a value in dB, a slew rate in V/µs
        assert_eq!(page_of(&row("オペアンプ (測った値)", "開ループ利得", 100.0, "dB"), &[spec(4, "AVD", 100.0, "V/mV")], &[], None).unwrap().found, Found::Value);
        assert_eq!(page_of(&row("オペアンプ (測った値)", "スルーレート", 0.3e6, "V/s"), &[spec(4, "SR", 0.3, "V/µs")], &[], None).unwrap().found, Found::Value);
        assert_eq!(page_of(&row("NTC", "R", 1e3, "Ω"), &[], &[], None), None);
    }

    #[test]
    fn a_point_read_off_a_graph_has_the_graphs_page() {
        let g = GraphRead { dest: Dest::DiodeForward, points: vec![(1e-3, 0.6), (1e-2, 0.72)], page: 2, path: "a.pdf".into() };
        let of = |v: f64| page_of(&row("ダイオード", "VF", v, "V"), &[spec(1, "VF", 1.0, "V")], &[&g], None).unwrap();
        assert_eq!((of(0.72).page, of(0.72).found), (2, Found::Graph));
        assert_eq!((of(1.0).page, of(1.0).found), (1, Found::Value));
        assert_eq!((of(0.9).page, of(0.9).found), (1, Found::Near), "typed by hand: no point of the graph");
    }

    /// Every item of the measured tables has symbols to look for.
    #[test]
    fn the_longest_name_gives_the_symbols() {
        assert_eq!(symbols("電源電流 (1 回路)")[0], "ISY");
        assert_eq!(symbols("ドロップアウト (0.5 A)")[0], "VI-VO");
        assert_eq!(symbols("VBE(sat)"), ["VBE(sat)"]);
        assert!(symbols("遅延 (A → Y)").is_empty());
    }
}
