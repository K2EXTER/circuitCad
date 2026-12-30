//! "かんたん作成" for three two-terminal kinds whose model follows from a few table values (Q1): an NTC thermistor (R25 and
//! B: `fit::NtcSpec`), a crystal or ceramic resonator (frequency, ESR, C0, C1, CL: `fit::CrystalSpec`) and a TVS diode
//! (VRWM, VBR at IT, VC at IPP: `fit::TvsSpec`), a zener diode from its table (`fit::ZenerSpec`), a comparator from its table
//! (`fit::ComparatorSpec`, the bundled LM393's template), and a relay with one coil and one contact (coil voltage and resistance,
//! operate and release voltages and times, contact resistance: `fit::RelaySpec`). The boxes hold the fields' text; `spec()` reads them, `part_lib::fit`
//! makes the model, and 「② シミュレーション」に入れる puts it in as a `.subckt` with the pins found by name.

use super::*;
use part_lib::fit::{self, Common, Fitted};

/// A number of a field: SPICE's suffixes (10k, 3p, 800u); for a frequency also "12M" / "12MHz" as mega (nobody means millihertz).
fn num(label: &str, t: &str, freq: bool) -> Result<f64, String> {
    let s = t.trim().trim_end_matches(['Ω', 'Ω']).trim();
    let s = if freq { s.trim_end_matches("Hz").trim_end_matches("hz") } else { s };
    let v = if freq && (s.ends_with('M') || s.ends_with("MEG") || s.ends_with("meg")) {
        s.trim_end_matches('M').trim_end_matches("MEG").trim_end_matches("meg").parse::<f64>().ok().map(|x| x * 1e6)
    } else {
        sim_core::parse_value(s.trim_end_matches(['V', 'v', 'A', 'F', 'K']))
    };
    v.filter(|v| v.is_finite()).ok_or_else(|| format!("{label}「{}」を数で入れてください (例: 10k、3p、12M)", t.trim()))
}

fn opt(label: &str, t: &str, freq: bool) -> Result<Option<f64>, String> {
    if t.trim().is_empty() { Ok(None) } else { num(label, t, freq).map(Some) }
}

fn common(name: &str, source: &str, description: String) -> Common {
    Common { part: name.into(), name: name.replace(['-', '.', ' '], "_"), source: source.into(), url: String::new(), description, read: String::new(), remarks: vec![] }
}

/// The NTC thermistor's boxes.
#[derive(Clone, Default)]
pub struct NtcInput {
    pub r25: String,
    pub b: String,
    pub b_range: String,
    /// "°C Ω" lines of the R-T table (optional).
    pub table: String,
    pub dissipation: String,
    /// The resistance-temperature columns of the open PDF, for picking a part when its name is none of theirs.
    pub columns: Vec<datasheet::rt_table::RtColumn>,
    pub found: Vec<(bool, String)>,
    pub result: Option<Result<Fitted, String>>,
    pub message: Option<(bool, String)>,
}

impl NtcInput {
    pub fn example() -> NtcInput {
        NtcInput { r25: "10k".into(), b: "3950".into(), b_range: "B25/50".into(), table: "0 32.6k\n25 10k\n50 3.59k\n100 680".into(), dissipation: "2".into(), ..Default::default() }
    }

    /// The boxes from a column of a data sheet's table: R25, B25/85 worked out from the table (its two temperatures, the way the
    /// makers name it; empty without them, so that the points below decide), and the points a step of 25 °C apart, enough to see
    /// where the B equation leaves the table.
    pub fn fill_from_column(&mut self, c: &datasheet::rt_table::RtColumn) {
        let short = |v: f64| fit::num::g(v, 6);
        self.r25 = c.r25().map_or(String::new(), short);
        let b = c.b(25.0, 85.0);
        self.b = b.map_or(String::new(), |b| format!("{b:.0}"));
        self.b_range = if b.is_some() { "B25/85".into() } else { String::new() };
        let picked: Vec<String> = c.points.iter().filter(|p| (-25.0..=125.0).contains(&p.0) && p.0 % 25.0 == 0.0).map(|(t, r)| format!("{} {}", short(*t), short(*r))).collect();
        self.table = picked.join("\n");
        let part = c.part.as_deref().unwrap_or("型番の無い列");
        self.found = vec![(true, format!("p.{} の抵抗-温度表の {part}: {} 点 ({}〜{} °C)。B25/85 は表の 25 °C と 85 °C の値から計算しました", c.page + 1, c.points.len(), short(c.points[0].0), short(c.points[c.points.len() - 1].0)))];
    }

    /// The column to take: the part's own by its name, else the one whose 25 °C resistance is the one in the box, else the only one.
    fn column_for(&self, name: &str) -> Option<usize> {
        let one = |f: &dyn Fn(&datasheet::rt_table::RtColumn) -> bool| {
            let hits: Vec<usize> = (0..self.columns.len()).filter(|i| f(&self.columns[*i])).collect();
            if let [i] = hits[..] { Some(i) } else { None }
        };
        let r25 = num("", &self.r25, false).ok();
        one(&|c| c.is_for(name)).or_else(|| one(&|c| matches!((c.r25(), r25), (Some(a), Some(b)) if (a / b - 1.0).abs() < 0.01))).or_else(|| (self.columns.len() == 1).then_some(0))
    }

    /// Reads the table's columns: the part's own into the boxes, else says how to choose.
    pub fn fill_from_columns(&mut self, columns: Vec<datasheet::rt_table::RtColumn>, name: &str) {
        self.columns = columns;
        match self.column_for(name) {
            Some(i) => {
                let c = self.columns[i].clone();
                self.fill_from_column(&c);
            }
            None if self.columns.is_empty() => self.found = vec![(false, "抵抗-温度表が見つかりません (温度の列と、温度が上がると下がる抵抗の列のある表を探します)。R25 と B 定数を表から入れてください".into())],
            None => self.found = vec![(false, format!("抵抗-温度表に {} 品あります。下の「表の列」で選ぶか、部品の名前を型番にしてから読んでください", self.columns.len()))],
        }
    }

    pub fn spec(&self, part: &str, source: &str) -> Result<fit::NtcSpec, String> {
        let r25 = num("25 °C の抵抗", &self.r25, false)?;
        let mut table = vec![];
        for l in self.table.lines().filter(|l| !l.trim().is_empty()) {
            let f: Vec<&str> = l.split_whitespace().collect();
            let [t, r] = f[..] else { return Err(format!("抵抗-温度表の行「{l}」は「温度 抵抗」の 2 つの数で書きます (例: 100 680)")) };
            table.push([num("温度", t, false)?, num("抵抗", r, false)?]);
        }
        // no B: the one that fits the table
        let (b, b_range) = if self.b.trim().is_empty() {
            fit::ntc_b_from_table(r25, &table).ok_or("B 定数を入れるか、抵抗-温度表に 25 ℃ 以外の点を入れてください (表から B を求めます)")?
        } else {
            (num("B 定数", &self.b, false)?, self.b_range.trim().to_string())
        };
        let description = format!("NTC サーミスタ {}Ω (25 ℃)・B 定数 {} K。温度が上がると抵抗が下がる", part_lib::passive::eng(r25), b.round());
        Ok(fit::NtcSpec { common: common(part, source, description), r25, b, b_range, table, dissipation: opt("熱放散定数", &self.dissipation, false)? })
    }
}

/// The crystal's boxes.
#[derive(Clone, Default)]
pub struct CrystalInput {
    pub f: String,
    pub esr: String,
    pub c0: String,
    pub c1: String,
    pub cl: String,
    pub result: Option<Result<Fitted, String>>,
    pub message: Option<(bool, String)>,
}

impl CrystalInput {
    /// The bundled XTAL_12MHz_3225's values.
    pub fn example() -> CrystalInput {
        CrystalInput { f: "12M".into(), esr: "40".into(), c0: "3p".into(), c1: "10f".into(), cl: String::new(), ..Default::default() }
    }

    pub fn spec(&self, part: &str, source: &str) -> Result<fit::CrystalSpec, String> {
        let f = num("周波数", &self.f, true)?;
        let description = format!("{} の水晶振動子 (等価回路: 直列の R-L-C と並列容量 C0)", show_hz(f));
        Ok(fit::CrystalSpec { common: common(part, source, description), f, esr: num("ESR", &self.esr, false)?, c0: num("並列容量 C0", &self.c0, false)?, c1: opt("等価直列容量 C1", &self.c1, false)?, cl: opt("負荷容量 CL", &self.cl, false)? })
    }
}

fn show_hz(f: f64) -> String {
    if f >= 1e6 { format!("{}MHz", f / 1e6) } else { format!("{}kHz", f / 1e3) }
}

/// The TVS diode's boxes.
#[derive(Clone, Default)]
pub struct TvsInput {
    pub vrwm: String,
    pub ir: String,
    pub vbr: String,
    pub it: String,
    pub vc: String,
    pub ipp: String,
    pub cj: String,
    pub bidirectional: bool,
    pub found: Vec<(bool, String)>,
    pub result: Option<Result<Fitted, String>>,
    pub message: Option<(bool, String)>,
}

impl TvsInput {
    /// SMBJ5.0A as its maker's table writes it (Littelfuse).
    pub fn example() -> TvsInput {
        TvsInput { vrwm: "5".into(), ir: "800u".into(), vbr: "6.4".into(), it: "10m".into(), vc: "9.2".into(), ipp: "65.2".into(), cj: String::new(), bidirectional: false, ..Default::default() }
    }

    pub fn spec(&self, part: &str, source: &str) -> Result<fit::TvsSpec, String> {
        if self.vc.trim().is_empty() || self.ipp.trim().is_empty() {
            return Err("クランプ電圧 VC とそのピーク電流 IPP が要ります。表に無いもの (ESD 保護ダイオードに多い) は、「クランプ電圧 対 ピークパルス電流」の図から 1 点読んで入れてください".into());
        }
        let vrwm = num("VRWM", &self.vrwm, false)?;
        let description = format!("TVS ダイオード ({}、VRWM {} V)。サージ・静電気を降伏でクランプする", if self.bidirectional { "双方向" } else { "単方向" }, self.vrwm.trim());
        Ok(fit::TvsSpec {
            common: common(part, source, description),
            vrwm,
            ir: num("IR", &self.ir, false)?,
            vbr: num("VBR", &self.vbr, false)?,
            it: num("IT", &self.it, false)?,
            vc: num("VC", &self.vc, false)?,
            ipp: num("IPP", &self.ipp, false)?,
            cj: opt("容量", &self.cj, false)?,
            bidirectional: self.bidirectional,
            below: None,
        })
    }

    /// The electrical characteristics table's typ (else min, for VBR; max for IR, VC) of each symbol, with its page and conditions.
    pub fn fill_from_pdf(&mut self, values: impl Fn(&str) -> Vec<datasheet::spec_table::SpecValue>) {
        self.found.clear();
        let si = |v: &datasheet::spec_table::SpecValue, x: f64| v.unit.as_deref().and_then(datasheet::spec_table::prefix).map_or(x, |k| x * k);
        let take = |syms: &[&str], pick: &dyn Fn(&datasheet::spec_table::SpecValue) -> Option<f64>| syms.iter().flat_map(|s| values(s)).find_map(|v| pick(&v).map(|x| (si(&v, x), v)));
        let typ_first = |v: &datasheet::spec_table::SpecValue| v.typ.or(v.min).or(v.max);
        let max_first = |v: &datasheet::spec_table::SpecValue| v.max.or(v.typ);
        let min_first = |v: &datasheet::spec_table::SpecValue| v.min.or(v.typ);
        let fields: [(&str, &[&str], &dyn Fn(&datasheet::spec_table::SpecValue) -> Option<f64>, usize); 6] = [
            ("VRWM", &["VRWM", "VRM", "VWM"], &max_first, 0),
            ("IR", &["IR", "IRM"], &max_first, 1),
            ("VBR", &["VBR", "V(BR)", "VBR(min)"], &min_first, 2),
            ("VC", &["VC", "VCL", "VCLAMP"], &max_first, 3),
            ("IPP", &["IPP", "IPPM"], &max_first, 4),
            ("容量", &["Cd", "CJ", "Cj", "C"], &typ_first, 5),
        ];
        for (label, syms, pick, k) in fields {
            match take(syms, pick) {
                Some((x, v)) => {
                    let text = part_lib::passive::eng(x);
                    *[&mut self.vrwm, &mut self.ir, &mut self.vbr, &mut self.vc, &mut self.ipp, &mut self.cj][k] = text.clone();
                    self.found.push((true, format!("{label} {text}: p.{}「{} {}」", v.page + 1, v.symbol, v.conditions.trim())));
                    // the test current is VBR's condition ("IT = 1 mA"), the peak current VC's when its own row is missing
                    if k == 2 && let Some(it) = condition_current(&v.conditions) {
                        self.it = part_lib::passive::eng(it);
                    }
                    if k == 3 && self.ipp.trim().is_empty() && let Some(i) = condition_current(&v.conditions) {
                        self.ipp = part_lib::passive::eng(i);
                    }
                }
                None => self.found.push((false, format!("{label} は表に見つかりませんでした"))),
            }
        }
        self.result = None;
    }
}

/// The current of a conditions text ("IR = 1 mA", "IPP = 5 A; tp = 8/20 µs"): the first number with an ampere unit.
/// The relay's boxes.
#[derive(Clone, Default)]
pub struct RelayInput {
    pub coil_v: String,
    pub coil_r: String,
    /// Volts, or a percentage of the rated voltage ("75%").
    pub operate_v: String,
    pub release_v: String,
    pub contact_r: String,
    pub operate_t: String,
    pub release_t: String,
    pub coil_l: String,
    pub make_only: bool,
    pub result: Option<Result<Fitted, String>>,
    pub message: Option<(bool, String)>,
}

impl RelayInput {
    /// Songle's SRD-05VDC-SL-C, the usual relay of hobby modules, as its table writes it: 5 V, 70 Ω, pull-in 75 % max,
    /// drop-out 10 % min, operate 10 ms max, release 5 ms max, contact 100 mΩ max.
    pub fn example() -> RelayInput {
        RelayInput { coil_v: "5".into(), coil_r: "70".into(), operate_v: "75%".into(), release_v: "10%".into(), contact_r: "100m".into(), operate_t: "10m".into(), release_t: "5m".into(), ..Default::default() }
    }

    /// A voltage box: volts, or "75%" of the rated voltage.
    fn volts(label: &str, t: &str, rated: f64) -> Result<f64, String> {
        match t.trim().strip_suffix('%') {
            Some(p) => p.trim().parse::<f64>().map(|p| p / 100.0 * rated).map_err(|_| format!("{label}「{}」を数で入れてください (例: 3.75 か 75%)", t.trim())),
            None => num(label, t, false),
        }
    }

    pub fn spec(&self, part: &str, source: &str) -> Result<fit::RelaySpec, String> {
        let coil_v = num("コイルの定格電圧", &self.coil_v, false)?;
        let description = format!("リレー (コイル {} V、{})", self.coil_v.trim(), if self.make_only { "メーク接点 1 つ" } else { "切り替え接点 1 つ" });
        Ok(fit::RelaySpec {
            common: common(part, source, description),
            coil_v,
            coil_r: num("コイルの抵抗", &self.coil_r, false)?,
            operate_v: Self::volts("動作電圧", &self.operate_v, coil_v)?,
            release_v: Self::volts("復帰電圧", &self.release_v, coil_v)?,
            contact_r: opt("接点の抵抗", &self.contact_r, false)?,
            operate_t: opt("動作時間", &self.operate_t, false)?,
            release_t: opt("復帰時間", &self.release_t, false)?,
            coil_l: opt("コイルのインダクタンス", &self.coil_l, false)?,
            make_only: self.make_only,
            poles: 1,
            polar: false,
        })
    }
}

fn condition_current(text: &str) -> Option<f64> {
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '=').filter(|w| !w.is_empty()).collect();
    for (k, w) in words.iter().enumerate() {
        let joined = match words.get(k + 1) {
            Some(u) if matches!(*u, "A" | "mA" | "µA" | "uA") => format!("{w}{u}"),
            _ => w.to_string(),
        };
        for (suffix, scale) in [("mA", 1e-3), ("µA", 1e-6), ("uA", 1e-6), ("A", 1.0)] {
            if let Some(n) = joined.strip_suffix(suffix).and_then(|n| n.parse::<f64>().ok()) {
                return Some(n * scale);
            }
        }
    }
    None
}

/// Pins by role, by name: a thermistor's two ends, a crystal's (X1/X2 of a four-pad one), a TVS's anode and cathode.
pub(super) const NTC_ROLES: &[(&str, &[&str])] = &[("端子 1", &["1", "A", "T1"]), ("端子 2", &["2", "B", "T2"])];
pub(super) const XTAL_ROLES: &[(&str, &[&str])] = &[("端子 1", &["X1", "XIN", "1", "A"]), ("端子 2", &["X2", "XOUT", "3", "2", "B"])];
pub(super) const TVS_ROLES: &[(&str, &[&str])] = &[("アノード", &["A", "ANODE", "1"]), ("カソード", &["K", "CATHODE", "2"])];
/// A relay's coil ends and contacts (IEC numbers too: A1・A2, 11 / 14 / 12).
pub(super) const RELAY_ROLES: &[(&str, &[&str])] = &[
    ("コイル 1", &["A1", "COIL+", "COIL1", "COIL", "L1", "+"]),
    ("コイル 2", &["A2", "COIL-", "COIL2", "L2", "-"]),
    ("COM", &["COM", "C", "11"]),
    ("NO", &["NO", "14"]),
    ("NC", &["NC", "12"]),
];

/// A comparator's pins as its model takes them (inp inn out vcc gnd), by name.
pub(super) const CMP_ROLES: &[(&str, &[&str])] = &[
    ("IN+", &["IN+", "INP", "+IN", "1IN+", "IN1+", "INA+"]),
    ("IN−", &["IN-", "IN−", "INN", "-IN", "1IN-", "IN1-", "INA-"]),
    ("OUT", &["OUT", "OUTPUT", "1OUT", "OUT1", "OUTA"]),
    ("VCC", &["VCC", "V+", "VDD", "VS", "VCC+"]),
    ("GND", &["GND", "V-", "VEE", "VSS"]),
];

/// The zener diode's boxes: the rows of its table.
#[derive(Clone, Default)]
pub struct ZenerInput {
    pub vz: String,
    pub izt: String,
    pub zzt: String,
    pub zzk: String,
    pub izk: String,
    pub vf: String,
    pub i_f: String,
    pub ir: String,
    pub vr: String,
    pub cj: String,
    /// The table's ZZT is typical (read off the PDF's header), else a maximum.
    pub zzt_typ: bool,
    /// What the PDF gave: (found, what and where).
    pub found: Vec<(bool, String)>,
    /// The PDF's lineup table (one row per part number), for picking another row.
    pub table: Vec<datasheet::lineup::ZenerRow>,
    pub result: Option<Result<Fitted, String>>,
    pub message: Option<(bool, String)>,
}

impl ZenerInput {
    /// One row of the PDF's table into the boxes, and the forward voltage from the table of ratings (`vf`: the open
    /// PDF's rows of a symbol).
    pub fn fill_from_row(&mut self, r: &datasheet::lineup::ZenerRow, vf: &[datasheet::spec_table::SpecValue]) {
        let e = |x: Option<f64>| x.map_or(String::new(), part_lib::passive::eng);
        self.found.clear();
        self.vz = fit::num::g(r.vz, 4);
        (self.izt, self.zzt, self.zzk, self.izk, self.ir, self.vr) = (e(r.izt), e(r.zzt), e(r.zzk), e(r.izk), e(r.ir), e(r.vr));
        self.zzt_typ = r.zzt_typ;
        self.found.push((true, format!("{}: p.{} の表の行 (VZ {} V、IZT {}、ZZT {} Ω{}、ZZK {} Ω を {}、IR {} を {} V)", r.part, r.page + 1, self.vz, self.izt, self.zzt, if r.zzt_typ { " typ" } else { "" }, self.zzk, self.izk, self.ir, self.vr)));
        for (what, v) in [("IZT", &r.izt), ("ZZT", &r.zzt)] {
            if v.is_none() {
                self.found.push((false, format!("{what} がこの行から読めませんでした")));
            }
        }
        // the forward voltage: a table row of VF (a maximum) with its current
        match vf.iter().find_map(|v| Some((v, v.max.or(v.typ)?))) {
            Some((v, x)) => {
                let k = v.unit.as_deref().and_then(datasheet::spec_table::prefix).unwrap_or(1.0);
                self.vf = fit::num::g(x * k, 4);
                self.i_f = v.condition("IF").map_or(String::new(), part_lib::passive::eng);
                self.found.push((!self.i_f.is_empty(), format!("VF {} V{}: p.{}「{} {}」", self.vf, if self.i_f.is_empty() { " (その電流 IF が読めないので入れてください)" } else { "" }, v.page + 1, v.symbol, v.conditions.trim())));
            }
            None => self.found.push((false, "順方向電圧 VF が表に見つかりませんでした (空でも作れます)".into())),
        }
        self.result = None;
    }
}

/// The rows of a lineup table whose part number the form's name starts with (the longest: "1N4735A" of "1N4735A-TAP").
pub(super) fn zener_row_for<'a>(rows: &'a [datasheet::lineup::ZenerRow], name: &str) -> Option<&'a datasheet::lineup::ZenerRow> {
    let up = name.trim().to_ascii_uppercase();
    rows.iter().filter(|r| !r.part.is_empty() && up.starts_with(&r.part.to_ascii_uppercase())).max_by_key(|r| r.part.len())
}

/// The amperes of a conditions text ("ISINK ≦ 4mA、VID = -1V" → 0.004).
fn amps_in(text: &str) -> Option<f64> {
    condition_current(&text.replace(['、', '≦', '≤', '<', '>', '≧', '≥', '(', ')'], " "))
}

/// The volts written after `key` in a conditions text ("入力オーバードライブ = 5mV、入力ステップ" → 0.005).
fn volts_after(text: &str, keys: &[&str]) -> Option<f64> {
    let low = text.to_lowercase();
    let at = keys.iter().find_map(|k| low.find(&k.to_lowercase()).map(|i| i + k.len()))?;
    let rest = low[at..].replace(['=', '、', ',', '≦'], " ");
    rest.split_whitespace().take(3).find_map(|w| {
        let w = w.trim_end_matches(|c: char| !c.is_alphanumeric());
        let (n, k) = if let Some(n) = w.strip_suffix("mv") { (n, 1e-3) } else if let Some(n) = w.strip_suffix("µv").or(w.strip_suffix("μv")) { (n, 1e-6) } else { (w.strip_suffix('v')?, 1.0) };
        n.parse::<f64>().ok().map(|x| x * k)
    })
}

impl ComparatorInput {
    /// Fills the boxes from the open PDF's table: the typ of each symbol at 25 °C (a row at another temperature is a
    /// limit), the part's own table first (`own`: the pages whose heading names it). The supply current of a table that
    /// counts all comparators ("すべてのコンパレータ", "all comparators") is divided by `units`.
    /// `all_units` reads a row's own words, which stand beside its values and not in its conditions: Some(true) when they
    /// count every comparator of the package ("静止電流 (すべてのコンパレータ)"), Some(false) when one ("コンパレータあたり").
    pub fn fill_from_pdf(&mut self, values: impl Fn(&str) -> Vec<datasheet::spec_table::SpecValue>, own: &[usize], units: usize, all_units: impl Fn(&datasheet::spec_table::SpecValue) -> Option<bool>) {
        use datasheet::spec_table::SpecValue;
        self.found.clear();
        let room = |v: &SpecValue| super::linear::temperatures(&v.conditions).iter().all(|t| (t - 25.0).abs() < 0.5);
        let rows = |symbols: &[&str]| -> Vec<SpecValue> {
            let mut r: Vec<SpecValue> = symbols.iter().flat_map(|s| values(s)).filter(room).collect();
            r.sort_by_key(|v| !own.contains(&v.page));
            r
        };
        let at = |v: &SpecValue| format!("p.{}「{} {}」", v.page + 1, v.symbol, v.conditions.trim());
        let si = |v: &SpecValue, x: f64, usual: f64| v.unit.as_deref().and_then(datasheet::spec_table::prefix).map_or(x * usual, |k| x * k);
        let show = super::linear::show;
        let mut found = vec![];
        // (name, symbols, usual unit, the box, its max box)
        let put = |found: &mut Vec<(bool, String)>, name: &str, symbols: &[&str], usual: f64, field: &mut String, max_field: Option<&mut String>, typ_or_min: bool| {
            let r = rows(symbols);
            match r.iter().find_map(|v| Some((v, if typ_or_min { v.typ.or(v.min)? } else { v.typ? }))) {
                Some((v, x)) => {
                    *field = show(si(v, x, usual));
                    let mut line = format!("{name} {field}: {}", at(v));
                    if let (Some(m), Some(max)) = (max_field, v.max) {
                        *m = show(si(v, max, usual).abs());
                        line += &format!("、max {m}");
                    }
                    found.push((true, line));
                    Some(v.clone())
                }
                None => {
                    found.push((false, format!("{name} の typ が表に見つかりません。自分で入れてください")));
                    None
                }
            }
        };
        put(&mut found, "オフセット", &["VIO", "VOS", "VOFFSET"], 1e-3, &mut self.vos, Some(&mut self.vos_max), false);
        put(&mut found, "バイアス電流", &["IIB", "IB"], 1e-9, &mut self.ib, Some(&mut self.ib_max), false);
        if let Some(v) = put(&mut found, "VOL", &["VOL", "VO(sat)", "VSAT"], 1e-3, &mut self.vol, None, false) {
            match amps_in(&v.conditions) {
                Some(i) => self.vol_at = show(i),
                None => found.push((false, format!("VOL の電流が条件「{}」から読めません", v.conditions.trim()))),
            }
        }
        put(&mut found, "シンク電流", &["IOL", "ISINK", "IO(sink)"], 1e-3, &mut self.isink, None, true);
        put(&mut found, "出力の漏れ電流", &["IOH-LKG", "IOH", "ILKG", "IOLKG"], 1e-9, &mut self.ioh, None, false);
        let mut iq = String::new();
        if let Some(v) = put(&mut found, "電源電流", &["IQ", "ICC", "IDD", "IS", "ISUPPLY"], 1e-3, &mut iq, None, false) {
            // the supply current of a package of several comparators is the package's (TI, onsemi), unless the row says
            // it is one comparator's ("コンパレータあたり", "per comparator")
            let low = format!("{} {}", v.conditions, v.symbol).to_lowercase();
            let one = low.contains("あたり") || low.contains("per comparator") || low.contains("per channel") || low.contains("each") || all_units(&v) == Some(false);
            let per = if !one && units > 1 { units } else { 1 };
            let x: f64 = sim_core::parse_value(&iq).unwrap_or_default();
            self.iq = show(x / per as f64);
            if per > 1 {
                found.push((true, format!("電源電流はパッケージ ({per} 回路) ぶんの値として、1 回路は {} にしました。表が 1 回路の値なら直してください", self.iq)));
            }
            if let Some(m) = v.max {
                self.iq_max = show(si(&v, m, 1e-3) / per as f64);
            }
        }
        // the gain: printed with its unit ("200 V/mV"), which the box takes as it is
        match rows(&["AVD", "AVOL", "AOL", "AV", "AVO"]).iter().find(|v| v.typ.is_some()) {
            Some(v) => {
                self.avd = format!("{} {}", fit::num::g(v.typ.unwrap_or_default(), 6), v.unit.as_deref().filter(|u| *u != "?").unwrap_or("V/mV"));
                found.push((true, format!("電圧利得 {}: {}{}", self.avd, at(v), if v.unit.is_none() { " (単位が読めないので V/mV とした)" } else { "" })));
            }
            None => found.push((false, "電圧利得 AVD の typ が表に見つかりません".into())),
        }
        // the response times: the row with a small overdrive, and the one with a TTL step
        let mut t = rows(&["tresponse", "tRESP", "tPD", "tPHL", "tPLH", "応答時間", "Response"]);
        if t.iter().any(|v| own.contains(&v.page)) {
            t.retain(|v| own.contains(&v.page));
        }
        let typ_t = |v: &SpecValue| v.typ.or(v.min).map(|x| si(v, x, 1e-6));
        let overdrive = |v: &&SpecValue| { let l = v.conditions.to_lowercase(); l.contains("overdrive") || l.contains("オーバードライブ") };
        let ttl = |v: &&SpecValue| v.conditions.to_uppercase().contains("TTL");
        match t.iter().filter(overdrive).find_map(|v| Some((v, typ_t(v)?))) {
            Some((v, x)) => {
                self.t_od = show(x);
                let od = volts_after(&v.conditions, &["overdrive", "オーバードライブ"]);
                if let Some(od) = od {
                    self.od = show(od);
                }
                found.push((true, format!("応答時間 {} (オーバードライブ {}): {}", self.t_od, self.od, at(v))));
            }
            // the conditions not read (a table of typical values only, TI's LM393): of two times, the small overdrive's is
            // the longer one, the TTL step's the shorter
            None => match t.iter().filter_map(|v| Some((v, typ_t(v)?))).collect::<Vec<_>>()[..] {
                [(a, x), (b, y)] => {
                    let ((vs, slow), (vf, fast)) = if x >= y { ((a, x), (b, y)) } else { ((b, y), (a, x)) };
                    (self.t_od, self.t_ttl) = (show(slow), show(fast));
                    if self.od.trim().is_empty() {
                        self.od = "5m".into();
                    }
                    found.push((true, format!("応答時間 {} (小さいオーバードライブ、2 つの長いほう。オーバードライブの量は条件から読めないので {} V にしました。表の文で確かめてください): {}", self.t_od, self.od, at(vs))));
                    found.push((true, format!("応答時間 (大きい入力) {}: {}", self.t_ttl, at(vf))));
                }
                _ => found.push((false, "小さいオーバードライブの応答時間が表に見つかりません".into())),
            },
        }
        if let Some((v, x)) = t.iter().filter(ttl).find_map(|v| Some((v, typ_t(v)?))) {
            self.t_ttl = show(x);
            found.push((true, format!("応答時間 (TTL の入力) {}: {}", self.t_ttl, at(v))));
        }
        // the input range's top: "(V+) − 1.5 V", read as a max of a few volts
        if let Some(v) = rows(&["VCM", "VICR", "VIC"]).iter().find(|v| v.max.is_some_and(|m| m > 0.0 && m < 3.0)) {
            self.vicr_head = show(v.max.unwrap_or_default());
            found.push((true, format!("入力範囲の上限 VCC − {} V: {}", self.vicr_head, at(v))));
        }
        found.push((true, "応答時間の測定回路 (プルアップの電圧・抵抗・判定の電圧) は、表の上の条件の文を見て入れてください (空なら 5 V・5.1 kΩ・1.4 V)".into()));
        self.found = found;
        self.result = None;
    }
}

impl ZenerInput {
    /// 1N4733A as its table writes it (5.1 V at 49 mA).
    pub fn example() -> ZenerInput {
        ZenerInput { vz: "5.1".into(), izt: "49m".into(), zzt: "7".into(), zzk: "550".into(), izk: "1m".into(), vf: "1.2".into(), i_f: "200m".into(), ir: "10u".into(), vr: "1".into(), ..Default::default() }
    }

    pub fn spec(&self, part: &str, source: &str) -> Result<fit::ZenerSpec, String> {
        // a pair of boxes: both, or neither
        let pair = |label: &str, a: &str, b: &str| -> Result<Option<(f64, f64)>, String> {
            match (opt(label, a, false)?, opt(label, b, false)?) {
                (Some(x), Some(y)) => Ok(Some((x, y))),
                (None, None) => Ok(None),
                _ => Err(format!("{label} は、値とその条件の 2 つとも入れてください (使わないなら 2 つとも空に)")),
            }
        };
        Ok(fit::ZenerSpec {
            common: common(part, source, format!("ツェナーダイオード {} V。逆向きで電圧を一定に保つ", self.vz.trim())),
            vz: num("ツェナー電圧 VZ", &self.vz, false)?,
            izt: num("試験電流 IZT", &self.izt, false)?,
            zzt: num("動抵抗 ZZT", &self.zzt, false)?,
            zzk: pair("膝の動抵抗 ZZK と IZK", &self.zzk, &self.izk)?,
            vf: pair("順方向電圧 VF と IF", &self.vf, &self.i_f)?,
            ir: pair("漏れ電流 IR と VR", &self.ir, &self.vr)?,
            cj: opt("容量", &self.cj, false)?,
            zzt_typ: self.zzt_typ,
        })
    }
}

/// The comparator's boxes: the typ values of its table.
#[derive(Clone, Default)]
pub struct ComparatorInput {
    pub vos: String,
    pub vos_max: String,
    pub ib: String,
    pub ib_max: String,
    pub avd: String,
    pub t_od: String,
    pub od: String,
    pub t_ttl: String,
    pub vpull: String,
    pub rpull: String,
    pub vth_out: String,
    pub vol: String,
    pub vol_at: String,
    pub isink: String,
    pub ioh: String,
    pub iq: String,
    pub iq_max: String,
    pub vicr_head: String,
    /// What the PDF gave: (found, what and where).
    pub found: Vec<(bool, String)>,
    pub result: Option<Result<Fitted, String>>,
    pub message: Option<(bool, String)>,
}

/// A voltage gain as the table prints it: 200 V/mV, 106 dB, or V/V as a plain number.
fn voltage_gain(text: &str) -> Result<f64, String> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let (n, k) = if let Some(n) = lower.strip_suffix("v/mv") {
        (n, Some(1e3))
    } else if let Some(n) = lower.strip_suffix("db") {
        (n, None)
    } else {
        (lower.trim_end_matches("v/v"), Some(1.0))
    };
    let v = sim_core::parse_value(n.trim()).filter(|v| *v > 0.0).ok_or_else(|| format!("電圧利得「{t}」が読めません。表の書き方のまま (200 V/mV)、dB (106 dB)、倍の数 (200k) のどれかで入れてください"))?;
    Ok(match k {
        Some(k) => v * k,
        None => 10f64.powf(v / 20.0),
    })
}

impl ComparatorInput {
    /// The bundled LM393's readings (TI's table).
    pub fn example() -> ComparatorInput {
        let Ok(fit::Spec::Comparator(s)) = serde_json::from_str::<fit::Spec>(include_str!("../../../part-lib/fits/LM393_SOIC-8.fit.json")) else { unreachable!("the bundled LM393 readings are a comparator") };
        let show = super::linear::show;
        ComparatorInput {
            vos: show(s.vos),
            vos_max: show(s.vos_max),
            ib: show(s.ib),
            ib_max: s.ib_max.map_or(String::new(), show),
            avd: format!("{} V/mV", fit::num::g(s.avd / 1e3, 4)),
            t_od: show(s.t_od),
            od: show(s.od),
            t_ttl: show(s.t_ttl),
            vpull: show(s.vpull),
            rpull: show(s.rpull),
            vth_out: show(s.vth_out),
            vol: show(s.vol),
            vol_at: show(s.vol_at),
            isink: show(s.isink),
            ioh: show(s.ioh),
            iq: show(s.iq),
            iq_max: show(s.iq_max),
            vicr_head: show(s.vicr_head),
            ..Default::default()
        }
    }

    pub fn spec(&self, part: &str, source: &str) -> Result<fit::ComparatorSpec, String> {
        // a box left empty takes the usual value of the data sheets' test circuit
        let or = |label: &str, t: &str, usual: f64| opt(label, t, false).map(|v| v.unwrap_or(usual));
        let vos = num("オフセット電圧", &self.vos, false)?;
        let t_od = num("応答時間", &self.t_od, false)?;
        let iq = num("電源電流", &self.iq, false)?;
        Ok(fit::ComparatorSpec {
            common: common(part, source, "コンパレータ。オープンコレクタ出力なのでプルアップ抵抗が要ります (IN− が IN+ より高いとき Low)。".into()),
            cite: source.into(),
            vos,
            vos_max: or("オフセット電圧の最大", &self.vos_max, vos.abs())?,
            vos_drift: None,
            vos_drift_note: String::new(),
            ib: num("バイアス電流", &self.ib, false)?,
            ib_max: opt("バイアス電流の最大", &self.ib_max, false)?,
            avd: voltage_gain(&self.avd)?,
            t_od,
            od: num("オーバードライブ", &self.od, false)?,
            t_ttl: or("大きい入力の応答時間", &self.t_ttl, t_od / 4.0)?,
            vpull: or("プルアップの電圧", &self.vpull, 5.0)?,
            rpull: or("プルアップの抵抗", &self.rpull, 5100.0)?,
            vth_out: or("出力の判定の電圧", &self.vth_out, 1.4)?,
            vol: num("VOL", &self.vol, false)?,
            vol_at: num("VOL の電流", &self.vol_at, false)?,
            isink: num("シンク電流", &self.isink, false)?,
            isink_note: String::new(),
            ioh: or("出力の漏れ電流", &self.ioh, 0.0)?,
            iq,
            iq_max: or("電源電流の最大", &self.iq_max, iq)?,
            vicr_head: or("入力範囲の上限", &self.vicr_head, 1.5)?,
        })
    }
}

/// Which of the boxes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Simple {
    Ntc,
    Crystal,
    Tvs,
    Relay,
    Zener,
    Comparator,
}

impl PartForm {
    /// Makes the model of a box from its fields.
    pub(super) fn simple_make(&mut self, k: Simple) {
        let (name, source) = (self.linear_name(match k { Simple::Ntc => "NTC", Simple::Crystal => "XTAL", Simple::Tvs => "TVS", Simple::Relay => "RELAY", Simple::Zener => "ZENER", Simple::Comparator => "CMP" }), self.linear_source());
        let r = match k {
            Simple::Ntc => self.ntc.spec(&name, &source).map(fit::Spec::Ntc),
            Simple::Crystal => self.xtal.spec(&name, &source).map(fit::Spec::Crystal),
            Simple::Tvs => self.tvs.spec(&name, &source).map(fit::Spec::Tvs),
            Simple::Relay => self.relay.spec(&name, &source).map(fit::Spec::Relay),
            Simple::Zener => self.zener.spec(&name, &source).map(fit::Spec::Zener),
            Simple::Comparator => self.cmp.spec(&name, &source).map(fit::Spec::Comparator),
        }
        .and_then(|s| fit::fit(&s));
        let (result, message) = match k {
            Simple::Ntc => (&mut self.ntc.result, &mut self.ntc.message),
            Simple::Crystal => (&mut self.xtal.result, &mut self.xtal.message),
            Simple::Tvs => (&mut self.tvs.result, &mut self.tvs.message),
            Simple::Relay => (&mut self.relay.result, &mut self.relay.message),
            Simple::Zener => (&mut self.zener.result, &mut self.zener.message),
            Simple::Comparator => (&mut self.cmp.result, &mut self.cmp.message),
        };
        *result = Some(r);
        *message = None;
    }

    /// The example of a box put in and made (`--form-ntc-example` and the like, for screenshots and tests).
    pub fn simple_example_and_make(&mut self, k: Simple) {
        if self.name.trim().is_empty() {
            self.name = match k {
                Simple::Ntc => "NTC_10k_B3950_2",
                Simple::Crystal => "XTAL_12MHz_2",
                Simple::Tvs => "SMBJ5.0A",
                Simple::Relay => "SRD-05VDC-SL-C",
                Simple::Zener => "1N4733A",
                Simple::Comparator => "LM393",
            }
            .into();
        }
        match k {
            Simple::Ntc => self.ntc = NtcInput::example(),
            Simple::Crystal => self.xtal = CrystalInput::example(),
            Simple::Tvs => self.tvs = TvsInput::example(),
            Simple::Relay => self.relay = RelayInput::example(),
            Simple::Zener => self.zener = ZenerInput::example(),
            Simple::Comparator => self.cmp = ComparatorInput::example(),
        }
        self.simple_make(k);
    }

    /// The zener boxes from the open PDF's lineup table: the row of the part's name (or the only row), else the table kept
    /// for picking a row.
    pub(super) fn zener_read_pdf(&mut self) {
        let Some(ds) = self.sheet.datasheet() else { return };
        let rows = ds.zener_rows();
        let mut vf = self.sheet.spec_values("VF");
        // Vishay writes VF in the ratings table ("Forward voltage (max.) IF = 200 mA VF 1.2 V"), one value column only
        if vf.is_empty() {
            let rt = ds.absolute_maximum();
            if let Some(v) = datasheet::absmax::pick(&rt, &["VF"]) {
                let i_f = datasheet::absmax::pick(&rt, &["IF"]).filter(|i| i.page == v.page && i.value < 2.0);
                let conditions = i_f.map_or(String::new(), |i| format!("IF = {} mA", fit::num::g(i.value * 1e3, 4)));
                vf.push(datasheet::spec_table::SpecValue { page: v.page, symbol: v.symbol.clone(), conditions, min: None, typ: None, max: Some(v.value), unit: Some("V".into()), rect: Default::default() });
            }
        }
        let z = &mut self.zener;
        z.found.clear();
        match zener_row_for(&rows, &self.name).or(if rows.len() == 1 { rows.first() } else { None }) {
            Some(r) => z.fill_from_row(r, &vf),
            None if rows.is_empty() => z.found.push((false, "型番ごとの行の表 (型番と VZ の列) が見つかりませんでした。値は下の欄に手で入れてください".into())),
            None => z.found.push((false, format!("表に {} 行あります (p.{})。下の「表の行」で型番を選んでください (部品の名前が型番で始まっていれば、その行を選びます)", rows.len(), rows[0].page + 1))),
        }
        z.table = rows;
    }

    /// The comparator boxes from the open PDF's table: the rows of the part's own table first (its heading names it:
    /// TI's LM393B and LM2903B have one each), the supply current per comparator (8 pins: 2, 14 pins: 4).
    pub(super) fn comparator_read_pdf(&mut self) {
        let Some(ds) = self.sheet.datasheet() else { return };
        let name = self.name.trim().to_string();
        let own = ds.part_table_pages(&name);
        let pins = self.pins_text.lines().filter(|l| !l.trim().is_empty()).count();
        let units = match pins {
            14 | 16 => 4,
            8 | 10 => 2,
            _ => 1,
        };
        // the words printed beside a row's values (its parameter's name and notes): within half a line of them
        let all_units = |v: &datasheet::spec_table::SpecValue| {
            let y = (v.rect.y0 + v.rect.y1) / 2.0;
            let beside: Vec<String> = ds.words(v.page).iter().filter(|w| ((w.rect.y0 + w.rect.y1) / 2.0 - y).abs() < 9.0 && w.rect.x1 < v.rect.x0).map(|w| w.text.to_lowercase()).collect();
            if beside.iter().any(|t| t.contains("あたり") || t == "per" || t.contains("each")) {
                Some(false)
            } else if beside.iter().any(|t| t.contains("すべて") || t.contains("total") || t == "all") {
                Some(true)
            } else {
                None
            }
        };
        let sheet = &self.sheet;
        self.cmp.fill_from_pdf(|s| sheet.spec_values_for(s, &name), &own, units, all_units);
        if own.is_empty() && !name.is_empty() {
            self.cmp.found.insert(0, (false, format!("「{name}」の名前の付いた表が見つからないので、どの表の値も使います。型番ごとに表が分かれたデータシートでは、部品の名前を型番にしてから読んでください")));
        }
    }

    /// The zener or comparator box read from the open PDF's table and made (`--form-zener-pdf`, `--form-comparator-pdf`);
    /// what was found goes to stderr.
    pub fn simple_from_pdf_and_make(&mut self, k: Simple) {
        match k {
            Simple::Zener => self.zener_read_pdf(),
            Simple::Comparator => self.comparator_read_pdf(),
            _ => return,
        }
        let found = if k == Simple::Zener { &self.zener.found } else { &self.cmp.found };
        for (ok, l) in found {
            eprintln!("{k:?} {}: {l}", if *ok { "found" } else { "missing" });
        }
        self.simple_make(k);
        let result = if k == Simple::Zener { &self.zener.result } else { &self.cmp.result };
        match result {
            Some(Ok(f)) => {
                for r in &f.rows {
                    eprintln!("{k:?} row {} {}: table {} model {}", r.item, r.at, r.datasheet, r.model);
                }
            }
            Some(Err(e)) => eprintln!("{k:?} not made: {e}"),
            None => {}
        }
    }

    /// The NTC boxes from the open PDF's resistance-temperature table.
    pub(super) fn ntc_read_pdf(&mut self) {
        let Some(ds) = self.sheet.datasheet() else { return };
        let columns = ds.rt_columns();
        self.ntc.fill_from_columns(columns, &self.name);
    }

    /// The same, and made (`--form-ntc-pdf`); what was found goes to stderr.
    pub fn ntc_from_pdf_and_make(&mut self) {
        self.ntc_read_pdf();
        for (ok, l) in &self.ntc.found {
            eprintln!("ntc {}: {l}", if *ok { "found" } else { "missing" });
        }
        self.simple_make(Simple::Ntc);
        if let Some(Ok(f)) = &self.ntc.result {
            for r in &f.rows {
                eprintln!("ntc row {} {}: table {} model {}", r.item, r.at, r.datasheet, r.model);
            }
        }
    }

    /// The TVS box read from the open PDF's table and made (`--form-tvs-pdf`); what was found goes to stderr.
    pub fn tvs_from_pdf_and_make(&mut self) {
        let sheet = &self.sheet;
        self.tvs.fill_from_pdf(|s| sheet.spec_values(s));
        for (ok, l) in &self.tvs.found {
            eprintln!("tvs {}: {l}", if *ok { "found" } else { "missing" });
        }
        self.simple_make(Simple::Tvs);
        if let Some(Ok(f)) = &self.tvs.result {
            for r in &f.rows {
                eprintln!("tvs row {} {}: table {} model {}", r.item, r.at, r.datasheet, r.model);
            }
        }
    }

    /// `simple_apply` for the command line.
    pub fn simple_apply_pub(&mut self, k: Simple) -> Result<String, String> {
        self.simple_apply(k)
    }

    /// Puts the made model into 「② シミュレーション」.
    pub(super) fn simple_apply(&mut self, k: Simple) -> Result<String, String> {
        let (result, roles) = match k {
            Simple::Ntc => (&self.ntc.result, NTC_ROLES),
            Simple::Crystal => (&self.xtal.result, XTAL_ROLES),
            Simple::Tvs => (&self.tvs.result, TVS_ROLES),
            // a make contact has no NC
            Simple::Relay => (&self.relay.result, if self.relay.make_only { &RELAY_ROLES[..4] } else { RELAY_ROLES }),
            Simple::Zener => (&self.zener.result, TVS_ROLES),
            Simple::Comparator => (&self.cmp.result, CMP_ROLES),
        };
        let Some(Ok(f)) = result.clone() else { return Err("モデルができていません".into()) };
        self.linear_apply(&f, roles)
    }

    fn simple_buttons(&mut self, ui: &mut egui::Ui, k: Simple, id: &str) {
        ui.horizontal(|ui| {
            if ui.button(i18n::tr("モデルを作ってずれを見る")).on_hover_text(i18n::tr("入れた値からモデルを作り、表の値とモデルの値を並べます")).clicked() {
                self.simple_make(k);
            }
            let made = matches!(match k { Simple::Ntc => &self.ntc.result, Simple::Crystal => &self.xtal.result, Simple::Tvs => &self.tvs.result, Simple::Relay => &self.relay.result, Simple::Zener => &self.zener.result, Simple::Comparator => &self.cmp.result }, Some(Ok(_)));
            if made && ui.button(i18n::tr("「② シミュレーション」に入れる")).on_hover_text(i18n::tr("作ったモデルと注記を、シミュレーションのタブに入れます。ピンは名前で探します")).clicked() {
                let m = self.simple_apply(k);
                let msg = Some(match m {
                    Ok(m) => (true, m),
                    Err(e) => (false, e),
                });
                match k {
                    Simple::Ntc => self.ntc.message = msg,
                    Simple::Crystal => self.xtal.message = msg,
                    Simple::Tvs => self.tvs.message = msg,
                    Simple::Relay => self.relay.message = msg,
                    Simple::Zener => self.zener.message = msg,
                    Simple::Comparator => self.cmp.message = msg,
                }
            }
        });
        let (result, message) = match k {
            Simple::Ntc => (&self.ntc.result, &self.ntc.message),
            Simple::Crystal => (&self.xtal.result, &self.xtal.message),
            Simple::Tvs => (&self.tvs.result, &self.tvs.message),
            Simple::Relay => (&self.relay.result, &self.relay.message),
            Simple::Zener => (&self.zener.result, &self.zener.message),
            Simple::Comparator => (&self.cmp.result, &self.cmp.message),
        };
        if let Some(Ok(f)) = result {
            super::mosfet::fit_table(ui, id, f);
        }
        Self::result_box(ui, result, message);
    }

    /// One row of fields: a label with its explanation, then (box, hint, width) pairs.
    fn simple_row(ui: &mut egui::Ui, label: &str, tip: &str, fields: Vec<(&mut String, &str, f32)>) {
        ui.label(i18n::tr_dyn(label)).on_hover_text(i18n::tr_dyn(tip));
        ui.horizontal(|ui| {
            for (f, hint, w) in fields {
                ui.add(egui::TextEdit::singleline(f).hint_text(hint).desired_width(w));
            }
        });
        ui.end_row();
    }

    pub(super) fn ntc_ui(&mut self, ui: &mut egui::Ui) {
        crate::icons::help_small(ui, "25 ℃ の抵抗と B 定数から", "データシートの表の「25 ℃ の抵抗 (R25)」と「B 定数 (B25/50 や B25/85)」を入れると、シミュレーションの温度で抵抗が変わるモデルを作ります (同梱の NTC_10k_B3950 と同じ形)。抵抗-温度表があれば何点か入れると、B の式とのずれが分かります");
        ui.horizontal_wrapped(|ui| {
            if self.sheet.has_doc() && ui.button(i18n::tr("PDF の抵抗-温度表から読む")).on_hover_text(i18n::tr("開いているデータシートの「温度ごとの抵抗値」の表から、部品の名前の型番の列を探して、25 ℃ の抵抗・B25/85・何点かの抵抗を入れます。入れた値は表と見比べてください")).clicked() {
                self.ntc_read_pdf();
            }
            if ui.button(i18n::tr("10kΩ・B3950 の例を入れる")).on_hover_text(i18n::tr("同梱の NTC_10k_B3950 と同じ値を入れます")).clicked() {
                self.simple_example_and_make(Simple::Ntc);
            }
        });
        if self.ntc.columns.len() > 1 {
            let mut pick = None;
            ui.horizontal(|ui| {
                ui.label(i18n::tr("表の列")).on_hover_text(i18n::tr("PDF の抵抗-温度表の型番と 25 ℃ の抵抗。選ぶとその列の値を欄に入れます"));
                let label = |c: &datasheet::rt_table::RtColumn| format!("{}  {}Ω", c.part.as_deref().unwrap_or("—"), c.r25().map_or("—".into(), part_lib::passive::eng));
                let now = self.ntc.column_for(&self.name).map_or("—".to_string(), |i| label(&self.ntc.columns[i]));
                egui::ComboBox::from_id_salt("ntc_table_column").selected_text(now).width(220.0).height(320.0).show_ui(ui, |ui| {
                    for (i, c) in self.ntc.columns.iter().enumerate() {
                        if ui.selectable_label(false, label(c)).clicked() {
                            pick = Some(i);
                        }
                    }
                });
            });
            if let Some(i) = pick {
                let c = self.ntc.columns[i].clone();
                self.ntc.fill_from_column(&c);
            }
        }
        for (ok, line) in &self.ntc.found {
            ui.colored_label(if *ok { crate::theme::ok() } else { crate::theme::warn() }, egui::RichText::new(line).small());
        }
        let n = &mut self.ntc;
        egui::Grid::new("ntc_inputs").num_columns(2).show(ui, |ui| {
            Self::simple_row(ui, "25 ℃ の抵抗 [Ω]", "R25。10k、4.7k のように", vec![(&mut n.r25, "10k", 80.0)]);
            Self::simple_row(ui, "B 定数 [K]・その範囲", "表の B 定数と、どの 2 つの温度で決めたか (B25/50・B25/85)。空にすると、下の抵抗-温度表に合う B を求めます (使う温度の範囲の点だけを入れると、その範囲で合います)", vec![(&mut n.b, "3950", 80.0), (&mut n.b_range, "B25/50", 80.0)]);
            Self::simple_row(ui, "熱放散定数 [mW/K]", "自己発熱の目安 (省略可。モデルには入らず、注記に書きます)", vec![(&mut n.dissipation, "2", 80.0)]);
        });
        ui.label(egui::RichText::new(i18n::tr("抵抗-温度表 (省略可、1 行に「温度 抵抗」)")).small());
        ui.add(egui::TextEdit::multiline(&mut n.table).desired_rows(3).desired_width(200.0).hint_text("100 680"));
        self.simple_buttons(ui, Simple::Ntc, "ntc_rows");
    }

    pub(super) fn crystal_ui(&mut self, ui: &mut egui::Ui) {
        crate::icons::help_small(ui, "周波数・ESR・並列容量から", "データシートの表の公称周波数・等価直列抵抗 (ESR)・並列容量 (C0、シャント容量) を入れると、直列の R-L-C と C0 の等価回路を作ります (同梱の水晶と同じ形)。等価直列容量 C1 (モーショナル容量) が表にあれば入れ、無ければふつうの値を使います。負荷容量 CL を入れると、公称周波数は CL を付けたときの周波数として直列共振を少し下げます");
        if ui.button(i18n::tr("12 MHz の例を入れる")).on_hover_text(i18n::tr("同梱の XTAL_12MHz_3225 と同じ値を入れます")).clicked() {
            self.simple_example_and_make(Simple::Crystal);
        }
        let x = &mut self.xtal;
        egui::Grid::new("xtal_inputs").num_columns(2).show(ui, |ui| {
            Self::simple_row(ui, "公称周波数 [Hz]", "12M (= 12 MHz)、32.768k のように", vec![(&mut x.f, "12M", 80.0)]);
            Self::simple_row(ui, "ESR [Ω]", "等価直列抵抗 (表の最大値)", vec![(&mut x.esr, "40", 80.0)]);
            Self::simple_row(ui, "並列容量 C0 [F]", "シャント容量。3p のように", vec![(&mut x.c0, "3p", 80.0)]);
            Self::simple_row(ui, "等価直列容量 C1 [F]", "モーショナル容量。表に無ければ空のまま", vec![(&mut x.c1, "5f", 80.0)]);
            Self::simple_row(ui, "負荷容量 CL [F]", "公称周波数の条件の負荷容量 (省略可)", vec![(&mut x.cl, "18p", 80.0)]);
        });
        self.simple_buttons(ui, Simple::Crystal, "xtal_rows");
    }

    pub(super) fn tvs_ui(&mut self, ui: &mut egui::Ui) {
        crate::icons::help_small(ui, "表の VRWM・VBR・VC から", "データシートの電気的特性の表の、逆方向の動作電圧 (VRWM) とそこでの漏れ電流 (IR)、降伏電圧 (VBR) とその試験電流 (IT)、ピークパルス電流 (IPP) でのクランプ電圧 (VC) を入れると、降伏とクランプを合わせたモデルを作ります。双方向のものは 2 つを向かい合わせにします");
        ui.horizontal_wrapped(|ui| {
            if self.sheet.has_doc() && ui.button(i18n::tr("PDF の表から読む")).on_hover_text(i18n::tr("開いているデータシートの表から VRWM・IR・VBR (と IT)・VC (と IPP)・容量を探して欄に入れます。入れた値は表と見比べてください")).clicked() {
                let sheet = &self.sheet;
                self.tvs.fill_from_pdf(|s| sheet.spec_values(s));
            }
            if ui.button(i18n::tr("SMBJ5.0A の例を入れる")).on_hover_text(i18n::tr("SMBJ5.0A (5 V の単方向 TVS) の表の値を入れます")).clicked() {
                self.simple_example_and_make(Simple::Tvs);
            }
            if ui.checkbox(&mut self.tvs.bidirectional, i18n::tr("双方向")).on_hover_text(i18n::tr("型番の末尾が CA のように、どちら向きの電圧もクランプするもの。記号も双方向 (三角形が向かい合う形) にします")).changed()
                && matches!(self.glyph.as_str(), "tvs" | "tvs_bi")
            {
                self.glyph = if self.tvs.bidirectional { "tvs_bi" } else { "tvs" }.into();
            }
        });
        for (ok, line) in &self.tvs.found {
            ui.colored_label(if *ok { crate::theme::ok() } else { crate::theme::warn() }, egui::RichText::new(line).small());
        }
        let t = &mut self.tvs;
        egui::Grid::new("tvs_inputs").num_columns(2).show(ui, |ui| {
            Self::simple_row(ui, "VRWM [V]・IR [A]", "逆方向の動作電圧 (この電圧まではほぼ流れない) と、そこでの漏れ電流 (表の最大値)", vec![(&mut t.vrwm, "5", 60.0), (&mut t.ir, "800u", 60.0)]);
            Self::simple_row(ui, "VBR [V]・IT [A]", "降伏電圧 (表の最小値か typ) と、その試験電流", vec![(&mut t.vbr, "6.4", 60.0), (&mut t.it, "10m", 60.0)]);
            Self::simple_row(ui, "VC [V]・IPP [A]", "ピークパルス電流でのクランプ電圧 (表の最大値) と、その電流", vec![(&mut t.vc, "9.2", 60.0), (&mut t.ipp, "65.2", 60.0)]);
            Self::simple_row(ui, "容量 [F]", "0 V での容量 (省略可)", vec![(&mut t.cj, "3n", 60.0)]);
        });
        self.simple_buttons(ui, Simple::Tvs, "tvs_rows");
    }

    pub(super) fn zener_ui(&mut self, ui: &mut egui::Ui) {
        crate::icons::help_small(ui, "表の VZ・IZT・ZZT から", "データシートの電気的特性の表の 1 行 (その型番の行) を写します。ツェナー電圧 VZ とその試験電流 IZT、そこでの動抵抗 ZZT (Zener Impedance)、膝の動抵抗 ZZK とその電流 IZK、順方向電圧 VF とその電流 IF、漏れ電流 IR とその逆電圧 VR です。VZ・IZT・ZZT があれば作れ、残りは空でも構いません。代表特性のグラフ (動抵抗 対 電流) まで合わせた同梱の 1N47xx より粗いモデルです");
        ui.horizontal_wrapped(|ui| {
            if self.sheet.has_doc() && ui.button(i18n::tr("PDF の表から読む")).on_hover_text(i18n::tr("開いているデータシートの型番ごとの表 (VZ・IZT・ZZT・ZZK…) から、部品の名前の型番の行を入れます。順方向電圧 VF は定格の表から探します")).clicked() {
                self.zener_read_pdf();
            }
            if ui.button(i18n::tr("1N4733A の例を入れる")).on_hover_text(i18n::tr("1N4733A (5.1 V、1 W) の表の値を入れます")).clicked() {
                self.simple_example_and_make(Simple::Zener);
            }
        });
        if !self.zener.table.is_empty() {
            let mut pick = None;
            ui.horizontal(|ui| {
                ui.label(i18n::tr("表の行")).on_hover_text(i18n::tr("PDF の表の型番。選ぶとその行の値を欄に入れ、部品の名前もその型番にします"));
                egui::ComboBox::from_id_salt("zener_table_row").selected_text(zener_row_for(&self.zener.table, &self.name).map_or("—".to_string(), |r| r.part.clone())).height(320.0).show_ui(ui, |ui| {
                    for (i, r) in self.zener.table.iter().enumerate() {
                        if ui.selectable_label(false, format!("{}  {} V", r.part, fit::num::g(r.vz, 4))).clicked() {
                            pick = Some(i);
                        }
                    }
                });
            });
            if let Some(i) = pick {
                let r = self.zener.table[i].clone();
                self.name = r.part.clone();
                let vf = self.sheet.spec_values("VF");
                self.zener.fill_from_row(&r, &vf);
            }
        }
        for (ok, line) in &self.zener.found {
            ui.colored_label(if *ok { crate::theme::ok() } else { crate::theme::warn() }, egui::RichText::new(line).small());
        }
        let z = &mut self.zener;
        egui::Grid::new("zener_inputs").num_columns(2).show(ui, |ui| {
            Self::simple_row(ui, "VZ [V]・IZT [A]", "ツェナー電圧 (表の公称値) と、その試験電流", vec![(&mut z.vz, "5.1", 60.0), (&mut z.izt, "49m", 60.0)]);
            Self::simple_row(ui, "ZZT [Ω]", "試験電流 IZT での動抵抗 (電流が変わったときの電圧の変わりやすさ。表の最大値)", vec![(&mut z.zzt, "7", 60.0)]);
            Self::simple_row(ui, "ZZK [Ω]・IZK [A]", "膝 (降伏し始める所) の動抵抗と、その電流 (省略可)。小さい電流で使うときの電圧の下がり方が決まります", vec![(&mut z.zzk, "550", 60.0), (&mut z.izk, "1m", 60.0)]);
            Self::simple_row(ui, "VF [V]・IF [A]", "順方向電圧と、その電流 (省略可。表の最大値)", vec![(&mut z.vf, "1.2", 60.0), (&mut z.i_f, "200m", 60.0)]);
            Self::simple_row(ui, "IR [A]・VR [V]", "漏れ電流と、その逆電圧 (省略可。モデルの値と比べるだけ)", vec![(&mut z.ir, "10u", 60.0), (&mut z.vr, "1", 60.0)]);
            Self::simple_row(ui, "容量 [F]", "0 V での容量 (省略可)", vec![(&mut z.cj, "", 60.0)]);
        });
        self.simple_buttons(ui, Simple::Zener, "zener_rows");
    }

    pub(super) fn comparator_ui(&mut self, ui: &mut egui::Ui) {
        crate::icons::help_small(ui, "表の typ の値から", "データシートの「電気的特性」の表の typ の値を、同梱のコンパレータ (LM393・LM339) と同じひな形に入れます。入力のオフセットとバイアス電流、電圧利得、応答時間 (小さいオーバードライブと大きい入力)、出力の Low の電圧とシンク電流、電源電流です。出力はオープンコレクタ (プルアップ抵抗が要る形) です。プッシュプル出力のコンパレータには、まだ合いません。応答時間の測定回路 (プルアップ 5 V・5.1 kΩ、1.4 V で判定) は、空なら TI の表の条件にします");
        ui.horizontal_wrapped(|ui| {
            if self.sheet.has_doc() && ui.button(i18n::tr("PDF の表から読む")).on_hover_text(i18n::tr("開いているデータシートの電気的特性の表から、25 ℃ の typ を探して欄に入れます。型番ごとに表が分かれているもの (LM393B と LM2903B など) は、部品の名前の型番の表を使います")).clicked() {
                self.comparator_read_pdf();
            }
            if ui.button(i18n::tr("LM393 の例を入れる")).on_hover_text(i18n::tr("同梱の LM393 と同じ値 (TI の表) を入れます")).clicked() {
                self.simple_example_and_make(Simple::Comparator);
            }
        });
        for (ok, line) in &self.cmp.found {
            ui.colored_label(if *ok { crate::theme::ok() } else { crate::theme::warn() }, egui::RichText::new(line).small());
        }
        let p = &mut self.cmp;
        egui::Grid::new("cmp_inputs").num_columns(2).show(ui, |ui| {
            Self::simple_row(ui, "オフセット typ・max [V]", "入力オフセット電圧 VIO。2m (= 2 mV) のように", vec![(&mut p.vos, "2m", 60.0), (&mut p.vos_max, "5m", 60.0)]);
            Self::simple_row(ui, "バイアス電流 typ・max [A]", "入力バイアス電流 IIB。ピンから流れ出る向き (PNP 入力) は負の数で (-25n)。max は大きさ", vec![(&mut p.ib, "-25n", 60.0), (&mut p.ib_max, "250n", 60.0)]);
            Self::simple_row(ui, "電圧利得 AVD", "大信号の電圧利得。表のまま「200 V/mV」、または dB、倍の数", vec![(&mut p.avd, "200 V/mV", 90.0)]);
            Self::simple_row(ui, "応答時間 [s]・オーバードライブ [V]", "小さいオーバードライブ (しきい値をどれだけ超えたか) での応答時間", vec![(&mut p.t_od, "1.3u", 60.0), (&mut p.od, "5m", 60.0)]);
            Self::simple_row(ui, "応答時間 (大きい入力) [s]", "TTL レベルの大きい入力での応答時間。空なら上の 1/4", vec![(&mut p.t_ttl, "300n", 60.0)]);
            Self::simple_row(ui, "測定回路: プルアップ [V]・[Ω]・判定 [V]", "応答時間の測定条件。出力のプルアップの電圧と抵抗、出力がこの電圧を横切るまでを測る。空なら 5 V・5.1 kΩ・1.4 V", vec![(&mut p.vpull, "5", 40.0), (&mut p.rpull, "5.1k", 50.0), (&mut p.vth_out, "1.4", 40.0)]);
            Self::simple_row(ui, "VOL [V]・その電流 [A]", "出力が Low のときの電圧と、そのシンク電流", vec![(&mut p.vol, "130m", 60.0), (&mut p.vol_at, "4m", 60.0)]);
            Self::simple_row(ui, "シンク電流 [A]", "出力が吸い込める最大の電流 (IOL、VOL = 1.5 V の typ)", vec![(&mut p.isink, "16m", 60.0)]);
            Self::simple_row(ui, "出力の漏れ電流 IOH [A]", "出力が High (オフ) のときの漏れ電流 (省略可)", vec![(&mut p.ioh, "0.1n", 60.0)]);
            Self::simple_row(ui, "電源電流 (1 回路) typ・max [A]", "コンパレータ 1 回路ぶんの電源電流。2 回路入りの表の値は 2 で割ります", vec![(&mut p.iq, "225u", 60.0), (&mut p.iq_max, "500u", 60.0)]);
            Self::simple_row(ui, "入力範囲の上限: VCC から [V]", "同相入力電圧の範囲が、電源より何 V 下で終わるか (VCC − 1.5 V なら 1.5)。空なら 1.5", vec![(&mut p.vicr_head, "1.5", 60.0)]);
        });
        self.simple_buttons(ui, Simple::Comparator, "cmp_rows");
    }

    /// Puts the pins of a relay (coil A1・A2, COM, NO, NC) into 「③ ピン」, its pads a row of holes (an IC's two rows want an even
    /// count; the relay's own pad places are drawn in 「④ 部品の形」).
    pub fn relay_pins(&mut self) {
        self.fp_preset.clear();
        self.pkg = PkgKind::Row;
        self.pins_text = if self.relay.make_only { "1 A1 left\n2 A2 left\n3 COM right\n4 NO right" } else { "1 A1 left\n2 A2 left\n3 COM right\n4 NO right\n5 NC right" }.into();
        self.prefix = "K".into();
    }

    pub(super) fn relay_ui(&mut self, ui: &mut egui::Ui) {
        crate::icons::help_small(ui, "コイルの値と接点の値から", "データシートのコイルの表 (定格電圧・コイル抵抗・動作電圧 (Pick-up / Must operate)・復帰電圧 (Drop-out / Must release)) と、接点の表 (接触抵抗・動作時間・復帰時間) を入れると、コイルの電圧で接点が切り替わるモデルを作ります (同梱の TQ2-L2-5V と同じ作り)。動作電圧と復帰電圧の間では前の状態のまま (ヒステリシス) です");
        ui.horizontal_wrapped(|ui| {
            if ui.button(i18n::tr("SRD-05VDC-SL-C の例を入れる")).on_hover_text(i18n::tr("工作のリレーモジュールによく載っている 5 V のリレーの表の値を入れます")).clicked() {
                self.simple_example_and_make(Simple::Relay);
            }
            ui.checkbox(&mut self.relay.make_only, i18n::tr("メーク接点だけ (1a)")).on_hover_text(i18n::tr("NC の無い、COM と NO だけのリレー (1 Form A)。チェックしないと切り替え接点 (1c: COM・NO・NC)"));
            if ui.button(i18n::tr("ピンを A1・A2・COM・NO・NC にする")).on_hover_text(i18n::tr("「③ ピン」をリレーのピン名にし、部品の形を 1 列の穴にします (番号とパッドの位置は、データシートの図に合わせて「③ ピン」「④ 部品の形」で直してください)")).clicked() {
                self.relay_pins();
            }
        });
        let r = &mut self.relay;
        egui::Grid::new("relay_inputs").num_columns(2).show(ui, |ui| {
            Self::simple_row(ui, "コイル: 定格電圧 [V]・抵抗 [Ω]", "コイルの表の定格電圧 (Nominal voltage) とコイル抵抗 (Coil resistance)", vec![(&mut r.coil_v, "5", 60.0), (&mut r.coil_r, "70", 60.0)]);
            Self::simple_row(ui, "動作電圧・復帰電圧 [V か %]", "これを超えると接点が動く電圧 (Pick-up、表の最大) と、これより下がると戻る電圧 (Drop-out、表の最小)。75% のように定格の割合でも書けます", vec![(&mut r.operate_v, "75%", 60.0), (&mut r.release_v, "10%", 60.0)]);
            Self::simple_row(ui, "接点の抵抗 [Ω]", "接触抵抗 (Contact resistance、初期の最大)。空なら 100m", vec![(&mut r.contact_r, "100m", 60.0)]);
            Self::simple_row(ui, "動作時間・復帰時間 [s]", "Operate time と Release time (表の最大)。空なら 0 (すぐ動く)", vec![(&mut r.operate_t, "10m", 60.0), (&mut r.release_t, "5m", 60.0)]);
            Self::simple_row(ui, "コイルのインダクタンス [H]", "表にあれば (省略可)。入れると電流がゆっくり立ち上がり、切ったときに逆起電力が出ます", vec![(&mut r.coil_l, "", 60.0)]);
        });
        self.simple_buttons(ui, Simple::Relay, "relay_rows");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_read_with_their_units() {
        assert_eq!(num("f", "12M", true), Ok(12e6));
        assert_eq!(num("f", "32.768kHz", true), Ok(32768.0));
        assert_eq!(num("c", "3p", false), Ok(3e-12));
        assert_eq!(num("r", "10kΩ", false), Ok(10e3));
        assert!(num("r", "abc", false).unwrap_err().contains("abc"));
        assert_eq!(condition_current("IR = 1 mA"), Some(1e-3));
        assert_eq!(condition_current("IPP = 5 A; tp = 8/20 µs"), Some(5.0));
    }

    /// The examples make the bundled models' parts (NTC, crystal) and the TVS; each goes into 「② シミュレーション」 by its pins'
    /// names and the part saves.
    #[test]
    fn the_examples_make_parts() {
        for (k, name, pins) in [(Simple::Ntc, "NTC10K", "1 1\n2 2"), (Simple::Crystal, "XTAL12", "1 X1\n2 GND\n3 X2\n4 GND"), (Simple::Tvs, "TVS5", "1 K\n2 A"), (Simple::Relay, "RLY5", "1 A1\n2 A2\n3 COM\n4 NO\n5 NC"), (Simple::Zener, "Z5V1", "1 K\n2 A"), (Simple::Comparator, "CMP1", "1 OUT\n2 IN-\n3 IN+\n4 GND\n8 VCC")] {
            let mut f = PartForm { name: name.into(), pins_text: pins.into(), ..Default::default() };
            f.simple_example_and_make(k);
            f.simple_apply(k).unwrap_or_else(|e| panic!("{k:?}: {e}"));
            let def = f.to_def().unwrap_or_else(|e| panic!("{k:?}: {e}"));
            let sim = def.sim.unwrap();
            assert!(sim.text.starts_with(".subckt"), "{k:?}");
            // the pins in the model's order: a crystal's X1 and X2, a TVS's anode then cathode
            let want: Vec<&str> = match k {
                Simple::Ntc => vec!["1", "2"],
                Simple::Crystal => vec!["1", "3"],
                Simple::Tvs => vec!["2", "1"],
                Simple::Relay => vec!["1", "2", "3", "4", "5"],
                Simple::Zener => vec!["2", "1"],
                Simple::Comparator => vec!["3", "2", "1", "8", "4"],
            };
            assert_eq!(sim.pins, want, "{k:?}");
        }
    }

    /// The comparator example is the bundled LM393's model, the gain reads as the table writes it, and an empty box of
    /// the test circuit takes the usual value.
    #[test]
    fn the_comparator_example_gives_the_bundled_model() {
        let s = ComparatorInput::example().spec("LM393", "test").unwrap();
        let made = fit::fit(&fit::Spec::Comparator(s.clone())).unwrap();
        let bundled: part_lib::PartDef = serde_json::from_str(include_str!("../../../part-lib/examples/LM393_SOIC-8.part.json")).unwrap();
        // (the offset's drift is not a box of the form: the lines that carry it differ)
        let body = |t: &str| t.lines().filter(|l| !l.contains("drift") && !l.starts_with('*')).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
        let (a, b) = (body(&made.text), body(&bundled.sim.unwrap().text));
        let same = a.iter().filter(|l| b.contains(l)).count();
        assert!(same * 10 >= a.len() * 9, "{same} of {}\n{}", a.len(), made.text);
        assert_eq!(voltage_gain("200 V/mV"), Ok(200e3));
        assert!((voltage_gain("106 dB").unwrap() - 199526.0).abs() < 1.0);
        assert_eq!(voltage_gain("200k"), Ok(200e3));
        assert!(voltage_gain("abc").unwrap_err().contains("V/mV"));
        let bare = ComparatorInput { t_ttl: String::new(), vpull: String::new(), rpull: String::new(), vth_out: String::new(), ..ComparatorInput::example() }.spec("C", "t").unwrap();
        assert_eq!((bare.t_ttl, bare.vpull, bare.rpull, bare.vth_out), (s.t_od / 4.0, 5.0, 5100.0, 1.4));
        assert!(ComparatorInput { vol: String::new(), ..ComparatorInput::example() }.spec("C", "t").unwrap_err().contains("VOL"));
        // a zener's pair of boxes wants both
        assert!(ZenerInput { izk: String::new(), ..ZenerInput::example() }.spec("Z", "t").unwrap_err().contains("2 つとも"));
    }

    /// The comparator's boxes from a table like TI's LM393B (JAJSIA8AH 5.5 / 5.7): the typ at 25 °C of the part's own
    /// pages, ±typ of the offset, the supply current of the package split per comparator, and of two response times
    /// whose overdrive is not in the conditions, the longer one the small overdrive's.
    #[test]
    fn a_comparator_reads_its_table() {
        use datasheet::spec_table::SpecValue;
        let row = |page: usize, symbol: &str, conditions: &str, v: [Option<f64>; 3], unit: &str| SpecValue { page, symbol: symbol.into(), conditions: conditions.into(), min: v[0], typ: v[1], max: v[2], unit: Some(unit.into()), rect: Default::default() };
        let table = vec![
            row(5, "VIO", "VS = 5V～36V", [Some(-2.5), Some(0.37), Some(2.5)], "mV"),
            row(5, "VIO", "VS = 5V～36V、TA = -40℃～+85℃", [Some(-4.0), None, Some(4.0)], "mV"),
            row(9, "VIO", "VCC = 5V", [None, Some(2.0), Some(5.0)], "mV"),
            row(5, "IIB", "", [None, Some(-3.5), Some(-25.0)], "nA"),
            row(5, "VOL", "ISINK ≦ 4mA、VID = -1V", [None, Some(110.0), Some(400.0)], "mV"),
            row(5, "IOL", "VOL = 1.5V", [Some(6.0), Some(21.0), None], "mA"),
            row(5, "IOH-LKG", "VO = 5V", [None, Some(0.1), None], "nA"),
            row(5, "IQ", "VS = 5V、無負荷", [None, Some(0.4), Some(0.6)], "mA"),
            row(5, "AVD", "VS = 15V", [Some(50.0), Some(200.0), None], "V/mV"),
            row(7, "tresponse", "", [None, Some(1.0), None], "µs"),
            row(7, "tresponse", "", [None, Some(0.3), None], "µs"),
        ];
        let values = |s: &str| table.iter().filter(|v| v.symbol == s).cloned().collect::<Vec<_>>();
        let mut c = ComparatorInput::default();
        c.fill_from_pdf(values, &[5, 7], 2, |_| None);
        let v = |s: &str| sim_core::parse_value(s).unwrap();
        assert!((v(&c.vos) - 0.37e-3).abs() < 1e-9 && (v(&c.vos_max) - 2.5e-3).abs() < 1e-9, "{} {}", c.vos, c.vos_max);
        assert!((v(&c.ib) + 3.5e-9).abs() < 1e-12 && (v(&c.ib_max) - 25e-9).abs() < 1e-12, "{} {}", c.ib, c.ib_max);
        assert!((v(&c.vol) - 0.11).abs() < 1e-9 && (v(&c.vol_at) - 4e-3).abs() < 1e-9, "{} {}", c.vol, c.vol_at);
        assert!((v(&c.isink) - 21e-3).abs() < 1e-9 && (v(&c.ioh) - 1e-10).abs() < 1e-15);
        assert!((v(&c.iq) - 200e-6).abs() < 1e-12 && (v(&c.iq_max) - 300e-6).abs() < 1e-12, "{} {}", c.iq, c.iq_max);
        assert_eq!(c.avd, "200 V/mV");
        assert!((v(&c.t_od) - 1e-6).abs() < 1e-12 && (v(&c.t_ttl) - 0.3e-6).abs() < 1e-12 && (v(&c.od) - 5e-3).abs() < 1e-12, "{} {} {}", c.t_od, c.t_ttl, c.od);
        assert!(c.found.iter().all(|(ok, line)| *ok || line.contains("AVD")), "{:?}", c.found);
        c.spec("LM393B", "test").unwrap();
        // a row that counts one comparator is not split
        let mut one = ComparatorInput::default();
        one.fill_from_pdf(|s: &str| if s == "IQ" { vec![row(5, "IQ", "コンパレータあたり", [None, Some(0.2), None], "mA")] } else { vec![] }, &[], 2, |_| None);
        assert!((v(&one.iq) - 200e-6).abs() < 1e-12, "{}", one.iq);
    }

    /// A zener's row of the lineup table into the boxes, VF from the table of ratings; the row of a longer name.
    #[test]
    fn a_zener_reads_its_row() {
        use datasheet::lineup::ZenerRow;
        let r = |part: &str, vz: f64| ZenerRow { page: 1, part: part.into(), vz, izt: Some(0.041), izk: Some(1e-3), zzt: Some(2.0), zzt_typ: true, zzk: Some(700.0), ir: Some(10e-6), vr: Some(3.0), izm: Some(0.146) };
        let rows = vec![r("1N4735", 6.2), r("1N4735A", 6.2), r("1N4736A", 6.8)];
        assert_eq!(zener_row_for(&rows, "1n4735a-tap").unwrap().part, "1N4735A");
        assert!(zener_row_for(&rows, "BZX55").is_none());
        let vf = datasheet::spec_table::SpecValue { page: 0, symbol: "VF".into(), conditions: "IF = 200 mA".into(), min: None, typ: None, max: Some(1.2), unit: Some("V".into()), rect: Default::default() };
        let mut z = ZenerInput::default();
        z.fill_from_row(&rows[1], &[vf]);
        assert_eq!((z.vz.as_str(), z.vf.as_str(), z.zzt_typ), ("6.2", "1.2", true));
        assert_eq!(sim_core::parse_value(&z.i_f).unwrap(), 0.2);
        let s = z.spec("1N4735A", "test").unwrap();
        assert!((s.izt - 0.041).abs() < 1e-12 && s.zzk == Some((700.0, 1e-3)) && s.zzt_typ, "{s:?}");
    }

    /// No B but a table: B is the one that fits it, its range said.
    #[test]
    fn an_ntc_reads_its_column_of_the_table() {
        use datasheet::rt_table::RtColumn;
        let r = |r25: f64, b: f64, part: &str| RtColumn { page: 9, part: Some(part.into()), points: (-8..=30).map(|k| (5.0 * k as f64, fit::ntc_r(r25, b, 5.0 * k as f64))).collect() };
        let all = vec![r(4700.0, 3977.0, "NTCLE100E3472***"), r(10e3, 3977.0, "NTCLE100E3103***")];
        let mut n = NtcInput::default();
        n.fill_from_columns(all.clone(), "NTCLE100E3103JB0");
        assert_eq!((n.r25.as_str(), n.b.as_str(), n.b_range.as_str(), n.table.lines().count()), ("10000", "3977", "B25/85", 7), "{}", n.table);
        assert!(n.found[0].0 && n.found[0].1.contains("p.10"));
        assert!(n.spec("X", "test").is_ok());
        // by the resistance in the box; neither: says to choose
        let mut n = NtcInput { r25: "4.7k".into(), ..Default::default() };
        n.fill_from_columns(all.clone(), "MY_NTC");
        assert_eq!(n.r25, "4700");
        let mut n = NtcInput::default();
        n.fill_from_columns(all, "MY_NTC");
        assert!(n.r25.is_empty() && !n.found[0].0);
    }

    #[test]
    fn an_ntc_without_b_takes_it_from_its_table() {
        let n = NtcInput { r25: "10k".into(), b: String::new(), table: "0 32.6k\n50 3.59k".into(), ..Default::default() };
        let s = n.spec("NTC", "test").unwrap();
        assert!((s.b - 3950.0).abs() < 60.0 && s.b_range.starts_with("B0/50"), "{} {}", s.b, s.b_range);
        assert!(NtcInput { table: String::new(), ..n }.spec("NTC", "test").unwrap_err().contains("抵抗-温度表"));
    }

    /// SRD-05VDC-SL-C's model: 71 mA at 5 V; 3 V (below the 3.75 V operate voltage) does not move it, 5 V does 10 ms later,
    /// 2 V (above the 0.5 V release voltage) keeps it, 0 V lets it go 5 ms later; the NC contact the other way round.
    #[test]
    fn a_relay_operates_and_releases_with_hysteresis_and_delay() {
        let mut f = PartForm { name: "SRD5".into(), ..Default::default() };
        f.simple_example_and_make(Simple::Relay);
        let Some(Ok(m)) = f.relay.result.clone() else { panic!("{:?}", f.relay.result) };
        assert!((m.rows[0].model - 71.43).abs() < 0.01, "{:?}", m.rows);
        let mut c = sim_core::Circuit::new();
        let n: Vec<usize> = ["coil", "com", "no", "nc"].iter().map(|x| c.node(x)).collect();
        sim_core::add_subckt_instance(&mut c, "K1", "SRD5", &m.text, &[n[0], 0, n[1], n[2], n[3]]).unwrap();
        // the coil: 3 V from 1 ms, 5 V from 10 ms, 2 V from 40 ms, 0 V from 60 ms
        let edge = 1e-5;
        let pwl = vec![(0.0, 0.0), (1e-3, 0.0), (1e-3 + edge, 3.0), (10e-3, 3.0), (10e-3 + edge, 5.0), (40e-3, 5.0), (40e-3 + edge, 2.0), (60e-3, 2.0), (60e-3 + edge, 0.0)];
        c.add(sim_core::Element::VSource { name: "Vcoil".into(), p: n[0], n: 0, wave: sim_core::Waveform::Pwl(pwl), ac: None });
        c.add(sim_core::Element::vdc("Vcom", n[1], 0, 1.0));
        c.add(sim_core::Element::Resistor { name: "Rno".into(), a: n[2], b: 0, r: 1e3 });
        c.add(sim_core::Element::Resistor { name: "Rnc".into(), a: n[3], b: 0, r: 1e3 });
        let t = sim_core::transient(&c, &sim_core::TranSettings { tstop: 80e-3, tstep: 1e-4, uic: false }).unwrap();
        let at = |node: &str, when: f64| {
            let k = t.time.iter().position(|x| *x >= when).unwrap();
            t.signal(&format!("V({node})")).unwrap().values[k]
        };
        for (when, on) in [(5e-3, false), (15e-3, false), (25e-3, true), (50e-3, true), (62e-3, true), (70e-3, false)] {
            let (closed, open) = if on { ("no", "nc") } else { ("nc", "no") };
            assert!(at(closed, when) > 0.99 && at(open, when) < 1e-3, "{} ms: {closed} {} V, {open} {} V", when * 1e3, at(closed, when), at(open, when));
        }
    }

    /// A TVS table as Nexperia writes one (PESD-like): the stand-off, leakage, breakdown with its test current, clamping with its
    /// pulse current, capacitance.
    #[test]
    fn a_tvs_table_fills_the_boxes() {
        use datasheet::spec_table::SpecValue;
        let v = |symbol: &str, cond: &str, min: Option<f64>, typ: Option<f64>, max: Option<f64>, unit: &str| SpecValue { page: 3, symbol: symbol.into(), conditions: cond.into(), min, typ, max, unit: Some(unit.into()), rect: datasheet::Rect { x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0 } };
        let table = [
            v("VRWM", "", None, None, Some(5.0), "V"),
            v("IR", "VRWM = 5 V", None, Some(5.0), Some(100.0), "nA"),
            v("VBR", "IR = 1 mA", Some(5.5), Some(6.8), Some(9.5), "V"),
            v("VCL", "IPP = 3 A; tp = 8/20 µs", None, None, Some(14.0), "V"),
            v("Cd", "f = 1 MHz; VR = 0 V", None, Some(10.0), Some(14.0), "pF"),
        ];
        let mut t = TvsInput::default();
        t.fill_from_pdf(|s| table.iter().filter(|x| x.symbol == s).cloned().collect());
        assert_eq!((t.vrwm.as_str(), t.ir.as_str(), t.vbr.as_str(), t.it.as_str(), t.vc.as_str(), t.ipp.as_str(), t.cj.as_str()), ("5", "100n", "5.5", "1m", "14", "3", "10p"), "{:?}", t.found);
        assert!(t.found.iter().any(|(ok, l)| !ok && l.starts_with("IPP")));
        let s = t.spec("PESD5V0", "test").unwrap();
        assert!(fit::fit(&fit::Spec::Tvs(s)).is_ok());
    }
}
