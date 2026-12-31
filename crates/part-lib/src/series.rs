//! A maker's series of parts that differ only by their value (a chip resistor in every E24 / E96 value), written once as a
//! `*.series.json` file and expanded into one library part per value. The library list shows the series as one row with a
//! value field; the schematic, the board and the CLI see ordinary parts named by their maker's part number.
//! Format and the series bundled so far: docs/part-format.md, docs/code-notes/part-lib/series.md.

use crate::PartDef;
use pcb_core::package::PackageSpec;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const SERIES_SUFFIX: &str = ".series.json";

/// The E24 values of a decade, times 100 (1.0, 1.1, ... 9.1).
pub const E24: [u16; 24] = [100, 110, 120, 130, 150, 160, 180, 200, 220, 240, 270, 300, 330, 360, 390, 430, 470, 510, 560, 620, 680, 750, 820, 910];

/// The E96 values of a decade, times 100 (1.00, 1.02, ... 9.76).
pub const E96: [u16; 96] = [
    100, 102, 105, 107, 110, 113, 115, 118, 121, 124, 127, 130, 133, 137, 140, 143, 147, 150, 154, 158, 162, 165, 169, 174, 178, 182, 187, 191, 196, 200, 205,
    210, 215, 221, 226, 232, 237, 243, 249, 255, 261, 267, 274, 280, 287, 294, 301, 309, 316, 324, 332, 340, 348, 357, 365, 374, 383, 392, 402, 412, 422,
    432, 442, 453, 464, 475, 487, 499, 511, 523, 536, 549, 562, 576, 590, 604, 619, 634, 649, 665, 681, 698, 715, 732, 750, 768, 787, 806, 825, 845, 866,
    887, 909, 931, 953, 976,
];

/// Which values the series is made in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueRange {
    /// "E24", "E96" (several are joined).
    pub sets: Vec<String>,
    /// Smallest and largest value, ohms.
    pub min: f64,
    pub max: f64,
}

/// A range of values (ohms, both ends included) with its own figures.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub min: f64,
    pub max: f64,
    #[serde(default)]
    pub tc_ppm: Option<f64>,
    /// The coefficient as the data sheet writes it when it is not the same either way ("+350〜−450"): `tc_ppm` is then its
    /// largest size.
    #[serde(default)]
    pub tc_text: Option<String>,
    #[serde(default)]
    pub p_max: Option<f64>,
    /// The E series made in this range when they are fewer than the series' own (KOA RK73H1H: only E24 below 10 Ω and above 1 MΩ).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sets: Option<Vec<String>>,
    /// The part number of this range when it is written another way (ROHM MCRS: the special code `L` from 1 Ω to 9.1 Ω).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mpn: Option<String>,
}

/// One value of a series made only in listed values, with its own part number (ROHM GMR50: 18 values from 5 mΩ to 220 mΩ, the
/// product and special codes in the part number changing from value to value).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub ohms: f64,
    pub mpn: String,
}

/// One series file. Only resistors for now (P2 in docs/candidates.md); capacitors come with their own fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeriesDef {
    /// The series' name as the maker writes it ("ERJ-3EKF").
    pub series: String,
    /// The name the maker sells the series under in other sizes or powers ("ERJ" for ERJ-1GJF … ERJ-6ENF): the library shows
    /// them as one row and picks the size on a drum. Empty for a series alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line: String,
    pub maker: String,
    pub category: String,
    /// One line: kind, tolerance, size.
    pub summary: String,
    /// The size in inches ("0603"), shown on the series' row in the library list.
    #[serde(default)]
    pub size: String,
    pub datasheet: String,
    /// Which documents the figures were read from, and when.
    pub checked: String,
    pub values: ValueRange,
    /// The part number with `{code}` where the value's code goes ("ERJ-3EKF{code}V").
    pub mpn: String,
    /// How the value is written in the part number ("sig23": an E-24 value as "sig2", another as "sig3": Susumu RG).
    /// "sig3" = three significant figures and the number of zeros, `R` for the
    /// decimal point below 100 (`1002` = 10 kΩ, `10R0` = 10 Ω; Panasonic ERJ, KOA RK73H, ROHM MCR).
    pub code: String,
    pub tolerance_pct: f64,
    /// The temperature coefficient's limit (either way), ppm/K.
    pub tc_ppm: f64,
    /// Rated power at up to `derate_from_c`, watts.
    pub p_max: f64,
    /// Limiting element voltage: the rated voltage is the smaller of this and √(P·R).
    pub v_limit: f64,
    #[serde(default)]
    pub v_overload: f64,
    pub derate_from_c: f64,
    /// Where the derating line reaches 0 W.
    pub derate_zero_c: f64,
    pub temp_min_c: f64,
    pub temp_max_c: f64,
    /// Ranges of value with their own temperature coefficient or rated power (KOA RK73H: ±100 ppm/K from 10 Ω to 1 MΩ, ±200 below
    /// and above; 0.125 W up to 1 kΩ in 0603). A value outside every band takes `tc_ppm` and `p_max`.
    #[serde(default)]
    pub bands: Vec<Band>,
    /// Quality marks from the data sheet ("AEC-Q200 Grade 0", "耐硫化"): shown on the series' row.
    #[serde(default)]
    pub quality: Vec<String>,
    pub height: f64,
    pub footprint_name: String,
    pub package: PackageSpec,
    /// Where the land pattern comes from.
    pub land: String,
    /// The body's size from the data sheet, in words.
    #[serde(default)]
    pub body: String,
    /// The body drawn on the board's silkscreen and in 3D (a leaded part lying down: its length and diameter).
    #[serde(default)]
    pub outline: Option<pcb_core::body::BodySpec>,
    /// The values the series is made in, each with its part number, when they are not an E series (`values.sets` empty;
    /// `mpn` and `code` are then not used).
    #[serde(default)]
    pub list: Vec<Listed>,
    /// A fusible resistor's overload: it burns open when it takes far more than its rated power (Vishay NFR25). None for an
    /// ordinary resistor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fusing: Option<Fusing>,
}

/// How a fusible resistor opens: the data sheet's fusing graphs (time to open against the overload power, as a band between
/// the shortest and the longest time), one per range of values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fusing {
    /// Where the graphs were read and how the formula was laid on them.
    pub source: String,
    /// How fast the part cools again below the fusing power (time constant, s).
    pub cool_s: f64,
    /// Where `cool_s` comes from.
    pub cool_note: String,
    pub bands: Vec<FuseBand>,
}

/// One fusing graph: the values (ohms, both ends included; the first band that holds a value is its own) and the time to open
/// t = a / (P − p0)^n (s, P in W) laid on the middle of the graph's band.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FuseBand {
    pub min: f64,
    pub max: f64,
    /// Below this power the part does not open (it only warms).
    pub p0: f64,
    pub a: f64,
    pub n: f64,
    /// The smallest power the graph's band starts at (W).
    pub start: f64,
    /// The band's longest and shortest time to open, read off the graph: (P W, t s).
    pub upper: Vec<(f64, f64)>,
    pub lower: Vec<(f64, f64)>,
}

impl FuseBand {
    /// The formula's time to open at a steady power, s (None below `p0`: it does not open).
    pub fn time(&self, p: f64) -> Option<f64> {
        (p > self.p0).then(|| self.a / (p - self.p0).powf(self.n))
    }

    /// The graph's band at the power `p`: (shortest, longest) time to open, where the graph has both lines.
    pub fn band_at(&self, p: f64) -> Option<(f64, f64)> {
        let at = |c: &[(f64, f64)]| -> Option<f64> {
            let i = c.windows(2).position(|w| p >= w[0].0 && p <= w[1].0)?;
            let ((x0, y0), (x1, y1)) = (c[i], c[i + 1]);
            let u = if x1 > x0 { (p - x0) / (x1 - x0) } else { 0.0 };
            Some((y0.ln() + u * (y1.ln() - y0.ln())).exp())
        };
        Some((at(&self.lower)?, at(&self.upper)?))
    }

    /// The graph's span of power (W): where both lines are drawn.
    pub fn span(&self) -> (f64, f64) {
        let first = |c: &[(f64, f64)]| c.first().map_or(0.0, |p| p.0);
        let last = |c: &[(f64, f64)]| c.last().map_or(0.0, |p| p.0);
        (first(&self.upper).max(first(&self.lower)), last(&self.upper).min(last(&self.lower)))
    }
}

impl Fusing {
    /// The graph the value `v` (ohms) is on.
    pub fn band(&self, v: f64) -> Option<&FuseBand> {
        self.bands.iter().find(|b| v >= b.min * (1.0 - 1e-9) && v <= b.max * (1.0 + 1e-9))
    }
}

/// The series that ship with the program (`crates/part-lib/series/`).
const BUNDLED: &[(&str, &str)] = &[
    ("ERJ-1GJF", include_str!("../series/ERJ-1GJF.series.json")),
    ("ERJ-2RKF", include_str!("../series/ERJ-2RKF.series.json")),
    ("ERJ-3EKF", include_str!("../series/ERJ-3EKF.series.json")),
    ("ERJ-6ENF", include_str!("../series/ERJ-6ENF.series.json")),
    ("RK73H1E", include_str!("../series/RK73H1E.series.json")),
    ("RK73H1J", include_str!("../series/RK73H1J.series.json")),
    ("RK73H2A", include_str!("../series/RK73H2A.series.json")),
    ("RK73H2B", include_str!("../series/RK73H2B.series.json")),
    ("MCR01S", include_str!("../series/MCR01S.series.json")),
    ("MCR03S", include_str!("../series/MCR03S.series.json")),
    ("MCR10S", include_str!("../series/MCR10S.series.json")),
    ("MCR18S", include_str!("../series/MCR18S.series.json")),
    ("CRCW0402", include_str!("../series/CRCW0402.series.json")),
    ("CRCW0603", include_str!("../series/CRCW0603.series.json")),
    ("CRCW0805", include_str!("../series/CRCW0805.series.json")),
    ("CRCW1206", include_str!("../series/CRCW1206.series.json")),
    ("AC0402", include_str!("../series/AC0402.series.json")),
    ("AC0603", include_str!("../series/AC0603.series.json")),
    ("AC0805", include_str!("../series/AC0805.series.json")),
    ("AC1206", include_str!("../series/AC1206.series.json")),
    ("RT0402", include_str!("../series/RT0402.series.json")),
    ("RT0603", include_str!("../series/RT0603.series.json")),
    ("RT0805", include_str!("../series/RT0805.series.json")),
    ("RG1005", include_str!("../series/RG1005.series.json")),
    ("RG1608", include_str!("../series/RG1608.series.json")),
    ("RG2012", include_str!("../series/RG2012.series.json")),
    ("CF1/4", include_str!("../series/CF1_4.series.json")),
    ("MF1/4D", include_str!("../series/MF1_4D.series.json")),
    ("GMR50", include_str!("../series/GMR50.series.json")),
    ("SQP200", include_str!("../series/SQP200.series.json")),
    ("SQP300", include_str!("../series/SQP300.series.json")),
    ("SQP500", include_str!("../series/SQP500.series.json")),
    ("SQP700", include_str!("../series/SQP700.series.json")),
    ("SQP10A", include_str!("../series/SQP10A.series.json")),
    ("NFR25", include_str!("../series/NFR25.series.json")),
    ("NFR25H", include_str!("../series/NFR25H.series.json")),
    ("PT0402", include_str!("../series/PT0402.series.json")),
    ("PT0603", include_str!("../series/PT0603.series.json")),
    ("PT0805", include_str!("../series/PT0805.series.json")),
    ("PT1206", include_str!("../series/PT1206.series.json")),
    ("PT2010", include_str!("../series/PT2010.series.json")),
    ("PT2512", include_str!("../series/PT2512.series.json")),
    ("MOSX1/2", include_str!("../series/MOSX1_2.series.json")),
    ("MOSX1", include_str!("../series/MOSX1.series.json")),
    ("MOSX2", include_str!("../series/MOSX2.series.json")),
    ("GMR100", include_str!("../series/GMR100.series.json")),
    ("GMR320", include_str!("../series/GMR320.series.json")),
    ("RK73H1H", include_str!("../series/RK73H1H.series.json")),
    ("RK73H2E", include_str!("../series/RK73H2E.series.json")),
    ("RK73HW2H", include_str!("../series/RK73HW2H.series.json")),
    ("RK73HW3A", include_str!("../series/RK73HW3A.series.json")),
    ("RK73HW3A2", include_str!("../series/RK73HW3A2.series.json")),
    ("CFS1/2", include_str!("../series/CFS1_2.series.json")),
    ("CFB1/2", include_str!("../series/CFB1_2.series.json")),
    ("MF1/4L", include_str!("../series/MF1_4L.series.json")),
    ("MF1/2D", include_str!("../series/MF1_2D.series.json")),
    ("MF1/2L", include_str!("../series/MF1_2L.series.json")),
    ("SQP15A", include_str!("../series/SQP15A.series.json")),
    ("SQP20A", include_str!("../series/SQP20A.series.json")),
    ("SQP25A", include_str!("../series/SQP25A.series.json")),
    ("SQP30A", include_str!("../series/SQP30A.series.json")),
    ("SQP40A", include_str!("../series/SQP40A.series.json")),
    ("NSP200", include_str!("../series/NSP200.series.json")),
    ("NSP300", include_str!("../series/NSP300.series.json")),
    ("NSP500", include_str!("../series/NSP500.series.json")),
    ("NSP700", include_str!("../series/NSP700.series.json")),
    ("NSP10A", include_str!("../series/NSP10A.series.json")),
    ("NSP15A", include_str!("../series/NSP15A.series.json")),
    ("NSP20A", include_str!("../series/NSP20A.series.json")),
    ("NSP25A", include_str!("../series/NSP25A.series.json")),
    ("NSP30A", include_str!("../series/NSP30A.series.json")),
    ("NSP40A", include_str!("../series/NSP40A.series.json")),
];

/// The bundled series, read once.
pub fn bundled() -> &'static [SeriesDef] {
    static SERIES: OnceLock<Vec<SeriesDef>> = OnceLock::new();
    SERIES.get_or_init(|| BUNDLED.iter().map(|(name, text)| serde_json::from_str(text).unwrap_or_else(|e| panic!("bundled series {name}: {e}"))).collect())
}

/// Every part of the bundled series, made once.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: OnceLock<Vec<PartDef>> = OnceLock::new();
    // one thread per series (about twenty), the parts in the order of the series
    PARTS.get_or_init(|| std::thread::scope(|scope| bundled().iter().map(|s| scope.spawn(|| s.expand())).collect::<Vec<_>>().into_iter().flat_map(|h| h.join().unwrap()).collect()))
}

/// Every series: the bundled ones, then the user's own (`own_series.rs`).
pub fn all() -> impl Iterator<Item = &'static SeriesDef> {
    bundled().iter().chain(crate::own_series::all())
}

/// The series a part belongs to and its value, by the part's name (`ERJ-3EKF1002V` → (ERJ-3EKF, 10 000)).
pub fn member(name: &str) -> Option<(&'static SeriesDef, f64)> {
    bundled_member(name).or_else(|| crate::own_series::member(name))
}

/// `member` among the bundled series only.
pub fn bundled_member(name: &str) -> Option<(&'static SeriesDef, f64)> {
    static INDEX: OnceLock<HashMap<String, (usize, f64)>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let mut m = HashMap::new();
        for (k, s) in bundled().iter().enumerate() {
            for v in s.values() {
                m.insert(s.part_name(v), (k, v));
            }
        }
        m
    });
    index.get(name).map(|&(k, v)| (&bundled()[k], v))
}

/// The series of the same line as `s` (`SeriesDef::line`), smallest first (by rated power, then size); `s` alone when it
/// has no line.
pub fn siblings(s: &SeriesDef) -> Vec<&'static SeriesDef> {
    let mut v: Vec<&SeriesDef> = all().filter(|x| if s.line.is_empty() { x.series == s.series } else { x.line == s.line && x.maker == s.maker }).collect();
    v.sort_by(|a, b| a.p_max.total_cmp(&b.p_max).then(a.size.cmp(&b.size)));
    v
}

/// The series that stands for its line in the library list until another size is picked: the 0603 one, else the smallest.
pub fn line_default(s: &'static SeriesDef) -> &'static SeriesDef {
    let v = siblings(s);
    v.iter().find(|x| x.size == "0603").or(v.first()).copied().unwrap_or(s)
}

impl SeriesDef {
    /// The series' size as its line's drum shows it: the size ("0603"), or the rated power ("5W") when the line's sizes are not
    /// told apart by the size (the SQP cement resistors are all "リード線").
    pub fn size_label(&self) -> String {
        let v = siblings(self);
        let same = v.iter().filter(|x| x.size == self.size).count() > 1;
        if same || self.size.is_empty() {
            let p = format!("{:.3}", self.p_max);
            let p = format!("{}W", p.trim_end_matches('0').trim_end_matches('.'));
            // two of one size among other sizes (KOA RK73H 2512, 1 W and 2 W): the size too
            if v.iter().any(|x| x.size != self.size) && !self.size.is_empty() { format!("{} {p}", self.size) } else { p }
        } else {
            self.size.clone()
        }
    }
}

/// A series by its name ("ERJ-3EKF", any case).
pub fn by_name(name: &str) -> Option<&'static SeriesDef> {
    all().find(|s| s.series.eq_ignore_ascii_case(name))
}

/// A resistance as people write it: `4.7k`, `4k7`, `10R`, `1M` (mega, not milli: nobody means 1 mΩ here), `2.2MΩ`, `100 ohm`.
pub fn parse_ohms(text: &str) -> Option<f64> {
    let mut s = text.trim().replace(['Ω', 'Ω'], "");
    for unit in ["ohms", "ohm", "OHM"] {
        if let Some(t) = s.strip_suffix(unit) {
            s = t.to_string();
        }
    }
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // a capital M alone is mega (4.7M, 1M, 2M2)
    let s = match s.find('M') {
        Some(i) if !s[i..].starts_with("Meg") => format!("{}{}", &s[..i], if i + 1 < s.len() { format!("Meg{}", &s[i + 1..]) } else { "Meg".into() }),
        _ => s.to_string(),
    };
    // `2Meg2` (the RKM style with mega): the digits after the letter are the fraction
    let s = match s.split_once("Meg") {
        Some((a, b)) if !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => format!("{a}.{b}Meg"),
        _ => s,
    };
    crate::ltspice_expr::spice_number(&s).filter(|v| v.is_finite() && *v > 0.0)
}

/// `10k`, `4.75k`, `1Meg`, `97.6`: how a value is shown (and read back by the simulator).
pub fn ohms_text(v: f64) -> String {
    crate::passive::eng(v)
}

/// The fields of a series part that depend on its value (`SeriesDef::varying`).
struct Varying {
    name: String,
    description: String,
    value: String,
    sub: String,
    text: String,
    limits: Vec<String>,
    rows: Vec<sch_core::SpecRow>,
    v_max: f64,
    power: f64,
}

impl SeriesDef {
    /// Every value the series is made in, smallest first (the union of its E series, within its range).
    pub fn values(&self) -> Vec<f64> {
        if !self.list.is_empty() {
            let mut v: Vec<f64> = self.list.iter().map(|l| l.ohms).collect();
            v.sort_by(f64::total_cmp);
            return v;
        }
        let mantissas = mantissas(true);
        let mut out = vec![];
        // decades from 0.01 Ω to 100 MΩ cover every chip resistor
        for exp in -4..=6 {
            for &m in &mantissas {
                let v = value_of(m, exp);
                if v >= self.values.min * (1.0 - 1e-9) && v <= self.values.max * (1.0 + 1e-9) && self.set_has(m, v) {
                    out.push(v);
                }
            }
        }
        out
    }

    /// The value's code in the part number (`sig3`: 1002, 10R0, 1004). None when the value cannot be written so.
    pub fn code(&self, v: f64) -> Option<String> {
        match self.code.as_str() {
            "sig3" => sig3(v),
            "sig2" => sig2(v),
            // Susumu RG: an E-24 value in three digits ("102"), another in four ("1021")
            "sig23" => sig2(v).filter(|_| E24.contains(&split(v).0)).or_else(|| sig3(v)),
            "rkm4" => rkm4(v),
            "rkmt" => rkmt(v),
            "sig3m" => sig3m(v),
            _ => None,
        }
    }

    /// The maker's part number of the value (`ERJ-3EKF1002V`).
    pub fn part_name(&self, v: f64) -> String {
        if let Some(l) = self.listed(v) {
            return l.mpn.clone();
        }
        self.band(v).and_then(|b| b.mpn.as_ref()).unwrap_or(&self.mpn).replace("{code}", &self.code(v).unwrap_or_else(|| ohms_text(v)))
    }

    /// The listed value `v` (within 0.05 %), for a series made in listed values.
    fn listed(&self, v: f64) -> Option<&Listed> {
        self.list.iter().find(|l| (l.ohms / v - 1.0).abs() < 5e-4)
    }

    /// The series' own value nearest to `v`, and whether it is exactly `v` (within 0.05 %).
    pub fn nearest(&self, v: f64) -> Option<(f64, bool)> {
        let best = self.values().into_iter().min_by(|a, b| (a.ln() - v.ln()).abs().total_cmp(&(b.ln() - v.ln()).abs()))?;
        Some((best, (best / v - 1.0).abs() < 5e-4))
    }

    /// The values next to `v` on either side (for "近い値" when `v` is not made).
    pub fn neighbours(&self, v: f64) -> (Option<f64>, Option<f64>) {
        let vals = self.values();
        let below = vals.iter().rev().find(|&&x| x < v * (1.0 - 5e-4)).copied();
        let above = vals.iter().find(|&&x| x > v * (1.0 + 5e-4)).copied();
        (below, above)
    }

    /// Is `v` one of the series' values?
    pub fn makes(&self, v: f64) -> bool {
        // without listing the values (the drum asks this for every row it draws): in range, and its figures in one of the sets
        if !self.list.is_empty() {
            return v.is_finite() && v > 0.0 && self.listed(v).is_some();
        }
        if !(v.is_finite() && v > 0.0) || v < self.values.min * (1.0 - 1e-9) || v > self.values.max * (1.0 + 1e-9) {
            return false;
        }
        let (m, d) = split(v);
        (compose(m, d) / v - 1.0).abs() < 5e-4 && self.set_has(m, v)
    }

    /// Are the figures `m` in one of the E series made at the value `v` (its band's own, else the series')?
    fn set_has(&self, m: u16, v: f64) -> bool {
        let sets = self.band(v).and_then(|b| b.sets.as_ref()).unwrap_or(&self.values.sets);
        sets.iter().any(|set| match set.as_str() {
            "E24" => E24.contains(&m),
            "E96" => E96.contains(&m),
            _ => false,
        })
    }

    /// The decades the series' values fall in: `d` for values from 10^d up to 10^(d+1) (10 Ω to 1 MΩ → 1 to 6).
    pub fn decades(&self) -> Vec<i32> {
        let lo = self.values.min.log10().floor() as i32;
        let hi = self.values.max.log10().floor() as i32;
        (lo..=hi).collect()
    }

    /// The value shown first when the series is picked: 10 kΩ if it is made, else the middle of the range.
    pub fn default_value(&self) -> f64 {
        let vals = self.values();
        vals.iter().copied().find(|&v| (v / 1e4 - 1.0).abs() < 1e-9).unwrap_or_else(|| vals[vals.len() / 2])
    }

    /// The rated continuous working voltage of the value: √(P·R), at most the limiting element voltage.
    pub fn rated_voltage(&self, v: f64) -> f64 {
        let v = (self.power_at(v) * v).sqrt();
        if self.v_limit > 0.0 { v.min(self.v_limit) } else { v }
    }

    fn band(&self, v: f64) -> Option<&Band> {
        self.bands.iter().find(|b| v >= b.min * (1.0 - 1e-9) && v <= b.max * (1.0 + 1e-9))
    }

    /// The temperature coefficient's limit at the value `v`, ppm/K.
    pub fn tc_at(&self, v: f64) -> f64 {
        self.band(v).and_then(|b| b.tc_ppm).unwrap_or(self.tc_ppm)
    }

    /// The temperature coefficient as the data sheet writes it at the value `v`: "±100", "+350〜−450".
    pub fn tc_label(&self, v: f64) -> String {
        self.band(v).and_then(|b| b.tc_text.clone()).unwrap_or_else(|| format!("±{}", self.tc_at(v)))
    }

    /// The rated power at the value `v` (up to `derate_from_c`), watts.
    pub fn power_at(&self, v: f64) -> f64 {
        self.band(v).and_then(|b| b.p_max).unwrap_or(self.p_max)
    }

    /// The part of one value.
    /// What changes from one value of the series to the next (the rest of the part is the same for every value).
    fn varying(&self, v: f64) -> Varying {
        let name = self.part_name(v);
        let (tc, power) = (self.tc_label(v), self.power_at(v));
        let value = ohms_text(v);
        let tol = self.tolerance_pct / 100.0;
        let sub = spice_name(&name);
        let quality = if self.quality.is_empty() { String::new() } else { format!("{}。", self.quality.join("・")) };
        let description = format!(
            "{} {} {} {} ±{}%。{} W ({} ℃まで。それより高い周囲温度では直線で下げ、{} ℃で 0)、この値で使える電圧 {} V ({})、温度係数 {} ppm/K、使える温度 {}〜{} ℃。{}{}。{}",
            self.maker,
            self.series,
            self.summary,
            value_label(v),
            self.tolerance_pct,
            power,
            self.derate_from_c,
            self.derate_zero_c,
            trim3(self.rated_voltage(v)),
            if self.v_limit > 0.0 { format!("√(電力×抵抗値) と素子の最高電圧 {} V の小さいほう", self.v_limit) } else { "√(電力×抵抗値)".into() },
            tc,
            self.temp_min_c,
            self.temp_max_c,
            quality,
            self.body,
            self.land
        );
        let text = format!(
            ".subckt {sub} 1 2\nR1 1 2 {value}\n* spread R1 {} {} resistance (data sheet: ±{} %)\n.ends",
            ohms_text(v * (1.0 - tol)),
            ohms_text(v * (1.0 + tol)),
            self.tolerance_pct
        );
        let limits = vec![
            format!("抵抗値はデータシートの公称値です。1 個ずつの違い (±{} %) は、「温度とばらつき」のばらつき解析と最悪ケースで動きます。", self.tolerance_pct),
            format!("温度係数は「{} ppm/K」という保証の範囲で、向きと大きさは 1 個ずつ違うので、モデルでは 0 (温度で値が変わらない) にしています。自己発熱の解析で効かせるときは、部品の設定で温度係数を入れてください。", tc),
            "寄生のインダクタンスと容量はデータシートに無いので入れていません。高い周波数 (数百 MHz 以上) では実物と違います。".into(),
            format!("定格の判定は {} W のままです。周囲温度が {} ℃を超えるときは、データシートの曲線のとおり下げて考えてください。", power, self.derate_from_c),
        ];
        let rows = vec![
            sch_core::SpecRow { name: "許容差".into(), value: format!("±{} %", self.tolerance_pct), condition: String::new() },
            sch_core::SpecRow { name: "温度係数".into(), value: format!("{} ppm/K", tc), condition: String::new() },
            sch_core::SpecRow { name: "定格電力".into(), value: format!("{} W", power), condition: format!("{} ℃まで。{} ℃で 0 W へ直線で下げる", self.derate_from_c, self.derate_zero_c) },
            sch_core::SpecRow { name: "素子の最高電圧".into(), value: format!("{} V", self.v_limit), condition: "定格電圧は √(電力×抵抗値) とこの値の小さいほう".into() },
            sch_core::SpecRow { name: "使える温度".into(), value: format!("{}〜{} ℃", self.temp_min_c, self.temp_max_c), condition: String::new() },
        ];
        // no limiting element voltage (a metal plate shunt: only √(P·R))
        let rows: Vec<_> = rows.into_iter().filter(|r| self.v_limit > 0.0 || r.name != "素子の最高電圧").collect();
        let rows = if self.v_overload > 0.0 {
            let mut r = rows;
            r.push(sch_core::SpecRow { name: "最大の過負荷電圧".into(), value: format!("{} V", self.v_overload), condition: "定格電圧 × 2.5 を 5 秒の試験".into() });
            r
        } else {
            rows
        };
        let v_max = self.rated_voltage(v);
        match self.fusing.as_ref().and_then(|f| f.band(v).map(|b| (f, b))) {
            Some((f, b)) => {
                let (description, text, limits, rows) = self.fusible(v, f, b, &sub, description, limits, rows);
                Varying { name, description, value, sub, text, limits, rows, v_max, power }
            }
            None => Varying { name, description, value, sub, text, limits, rows, v_max, power },
        }
    }

    /// A fusible resistor's value: the resistor and, beside it, a heat node that opens it when the power it takes stays above the
    /// fusing graph's start long enough (`FuseBand`), with the words that say so.
    #[allow(clippy::too_many_arguments)]
    fn fusible(&self, v: f64, f: &Fusing, b: &FuseBand, sub: &str, description: String, mut limits: Vec<String>, mut rows: Vec<sch_core::SpecRow>) -> (String, String, Vec<String>, Vec<sch_core::SpecRow>) {
        let tol = self.tolerance_pct / 100.0;
        let (lo, hi) = b.span();
        // an example in the graph's span: a third of the way in
        let p_ex = ((lo + (hi - lo) / 3.0) * 10.0).round() / 10.0;
        let ex = match (b.time(p_ex), b.band_at(p_ex)) {
            (Some(t), Some((s, l))) => format!("{} W では約 {} s で切れる (データシートの帯は {}〜{} s)", trim3(p_ex), sig2t(t), sig2t(s), sig2t(l)),
            _ => String::new(),
        };
        let range = if b.max >= self.values.max * (1.0 - 1e-9) { format!("{} 以上", value_label(b.min)) } else { format!("{}〜{}", value_label(b.min), value_label(b.max)) };
        let v_fuse = (b.p0 * v).sqrt();
        let i_fuse = (b.p0 / v).sqrt();
        let description = format!(
            "{description}。ふつうの抵抗として使い、故障で大きな電力 (定格の 10 倍以上) がかかると焼き切れて開き、その先を守る (燃えない)。この値 ({range} の図) は {} W (この値で {} V・{} A) を超えると切れ始め、{ex}。切れたら元に戻らない。電源の入口や、ショートしたら止めたい線に入れる。修理で開いていたら、まずその先のショートを疑う",
            trim3(b.p0),
            trim3(v_fuse),
            trim3(i_fuse),
        );
        let text = format!(
            ".subckt {sub} 1 2\n\
             * fusible resistor: x (volts) counts toward opening at 1 while the power in R1 is above {p0} W: the rate is\n\
             * 0.95 / t with t = {a} / (P - {p0})^{n} s (the middle of the data sheet's fusing graph for {} to {} ohm);\n\
             * below {p0} W x cools away (time constant {cool} s). Open, it stays open (from x = 0.9 a latch pushes x up).\n\
             Vs 1 m DC 0\n\
             R1 m n {value}\n\
             * spread R1 {} {} resistance (data sheet: ±{} %)\n\
             Bq 0 x I=min(time*1e6,1)*if(V(m,n)*I(Vs)>{p0}, 0.95*pow(max(V(m,n)*I(Vs)-{p0},1e-12),{n})/{a}, -V(x)/{cool})+100*limit((V(x)-0.9)*1000,0,1)\n\
             Cx x 0 1\n\
             Rx x 0 1e12\n\
             Bc c 0 V=1-V(x)\n\
             Rc c 0 1Meg\n\
             S1 n 2 c 0 SWF\n\
             .model SWF SW(RON=1e-4 ROFF=1G VT=0.05 VW=0.02)\n\
             .ends",
            ohms_text(b.min),
            ohms_text(b.max),
            ohms_text(v * (1.0 - tol)),
            ohms_text(v * (1.0 + tol)),
            self.tolerance_pct,
            p0 = b.p0,
            a = b.a,
            n = b.n,
            cool = f.cool_s,
            value = ohms_text(v),
        );
        limits.push(format!(
            "切れるまでの時間の出どころ: {}。この値の図 ({range}) の帯の中ほどに合わせ、帯の幅 (同じ電力で 5〜100 倍ほど違う) は入っていません。{} W より小さい電力では切れません (図の帯は {} W から)。",
            f.source,
            trim3(b.p0),
            trim3(b.start)
        ));
        limits.push(format!("データシートの「切れた」は抵抗が 100 倍以上になることで、モデルでは開きます (1 GΩ)。一度切れたら元に戻りません。図は電圧を一定にして測ったもので、電流を一定にした回路では切れる時間が違います。{}。", f.cool_note));
        rows.push(sch_core::SpecRow { name: "切れ始める電力".into(), value: format!("{} W", trim3(b.p0)), condition: format!("{range} の溶断特性の図から (当てはめ)") });
        rows.push(sch_core::SpecRow { name: "切れる時間".into(), value: format!("{}〜{} s", sig2t(b.lower.first().map_or(0.0, |p| p.1)), sig2t(b.upper.first().map_or(0.0, |p| p.1))), condition: format!("{} W (図の帯の左端)", trim3(lo)) });
        rows.push(sch_core::SpecRow { name: "切れる時間".into(), value: format!("{}〜{} s", sig2t(b.lower.last().map_or(0.0, |p| p.1)), sig2t(b.upper.last().map_or(0.0, |p| p.1))), condition: format!("{} W (図の帯の右端)", trim3(hi)) });
        (description, text, limits, rows)
    }

    /// The part of one value.
    pub fn part(&self, v: f64) -> PartDef {
        self.try_part(v).unwrap_or_else(|e| panic!("series {}: {e}", self.series))
    }

    /// The part of one value, or why its fields do not make a part (a series file written by hand).
    pub fn try_part(&self, v: f64) -> Result<PartDef, String> {
        let Varying { name, description, value, sub, text, limits, rows, v_max, power } = self.varying(v);
        let json = serde_json::json!({
            "name": name,
            "category": self.category,
            "description": description,
            "datasheet": self.datasheet,
            "prefix": "R",
            "value": value,
            "pins": [ { "number": "1", "name": "1", "side": "left" }, { "number": "2", "name": "2", "side": "right" } ],
            "package": self.package,
            "footprint_name": self.footprint_name,
            "height": self.height,
            "sim": {
                "kind": "subckt",
                "element": "",
                "name": sub,
                "text": text,
                "pins": ["1", "2"],
                "params": {},
                "limits": limits,
                "origin": { "kind": "equivalent", "source": format!("{} {} のデータシートの公称値と許容差 ({})", self.maker, self.series, self.checked) }
            },
            "ratings": { "v_max": v_max, "p_max": power, "t_max": self.derate_zero_c, "derate_from": self.derate_from_c, "rows": rows },
            "glyph": "resistor",
            "body": self.outline
        });
        serde_json::from_value(json).map_err(|e| format!("{name}: {e}"))
    }

    /// One part for every value.
    /// The same as `part` for each value, but the part is built (through JSON) only once and the fields that change are put into a
    /// copy of it for the others: 15 000 parts through JSON took 0.3 s at every start of the app and of `ccad`.
    pub fn expand(&self) -> Vec<PartDef> {
        let values = self.values();
        let Some(&first) = values.first() else { return vec![] };
        let template = self.part(first);
        values
            .into_iter()
            .map(|v| {
                let Varying { name, description, value, sub, text, limits, rows, v_max, power } = self.varying(v);
                let mut p = template.clone();
                p.name = name;
                p.description = description;
                p.value = Some(value);
                if let Some(sim) = p.sim.as_mut() {
                    sim.name = sub;
                    sim.text = text;
                    sim.limits = limits;
                }
                if let Some(r) = p.ratings.as_mut() {
                    r.v_max = Some(v_max);
                    r.p_max = Some(power);
                    r.t_max = Some(self.derate_zero_c);
                    r.derate_from = Some(self.derate_from_c);
                    r.rows = rows;
                }
                p
            })
            .collect()
    }

    /// The values in words: "E24・E96 の 10 Ω〜1 MΩ".
    pub fn range_text(&self) -> String {
        if !self.list.is_empty() {
            let v = self.values();
            return format!("{} 個の値 ({}〜{})", v.len(), value_label(v[0]), value_label(v[v.len() - 1]));
        }
        format!("{} の {}〜{}", self.values.sets.join("・"), value_label(self.values.min), value_label(self.values.max))
    }
}

/// The significant figures of a decade (times 100: 470 is 4.7): E24 alone, or with `fine` E24 and E96 together (114 a decade).
pub fn mantissas(fine: bool) -> Vec<u16> {
    let mut m: Vec<u16> = E24.to_vec();
    if fine {
        m.extend(E96);
        m.sort_unstable();
        m.dedup();
    }
    m
}

/// A value from its significant figures (times 100) and its decade: (470, 3) is 4.7 kΩ.
pub fn compose(m: u16, decade: i32) -> f64 {
    value_of(m, decade - 2)
}

/// The significant figures (times 100) and the decade of a value: 4.7 kΩ is (470, 3).
pub fn split(v: f64) -> (u16, i32) {
    let decade = v.log10().floor() as i32;
    let m = (v / 10f64.powi(decade - 2)).round() as u16;
    // 9.995 rounds up to 1000: the next decade's 1.00
    if m >= 1000 { (100, decade + 1) } else { (m, decade) }
}

/// The decade as a multiplier, as the colour code reads it: 3 is "×1k".
pub fn decade_label(decade: i32) -> String {
    let unit = match decade {
        d if d >= 6 => ("M", d - 6),
        d if d >= 3 => ("k", d - 3),
        // below 1 Ω (shunts and cement resistors from 10 mΩ): ×0.1, ×0.01
        d if d < 0 => return format!("×0.{}1", "0".repeat((-d - 1) as usize)),
        d => ("", d),
    };
    format!("×{}{}", 10u32.pow(unit.1 as u32), unit.0)
}

/// `m` (the mantissa times 100) times 10^`exp`, rounded to the digits it has.
fn value_of(m: u16, exp: i32) -> f64 {
    let v = m as f64 * 10f64.powi(exp);
    // 1.02 × 10^-1 must come out as 10.2, not 10.199999...
    let digits = 3 - (v.log10().floor() as i32 + 1);
    let scale = 10f64.powi(digits.max(0));
    (v * scale).round() / scale
}

/// Three significant figures and the number of zeros; `R` for the decimal point below 100 Ω.
fn sig3(v: f64) -> Option<String> {
    if !(v.is_finite() && v > 0.0) {
        return None;
    }
    let exp = v.log10().floor() as i32; // 10.2 → 1, 1000 → 3
    let m = (v / 10f64.powi(exp - 2)).round() as u32; // 102, 100
    if !(100..1000).contains(&m) {
        return None;
    }
    let digits = format!("{m}");
    Some(match exp {
        e if e >= 2 => format!("{digits}{}", e - 2),
        1 => format!("{}R{}", &digits[..2], &digits[2..]),
        0 => format!("{}R{}", &digits[..1], &digits[1..]),
        _ => return None,
    })
}

/// Three significant figures and one digit for the power of ten they are multiplied by, 7 to 9 for 10^-3 to 10^-1 (Vishay's
/// unified part numbers, NFR25): `2207` = 0.22 Ω, `4708` = 4.7 Ω, `1009` = 10 Ω, `1001` = 1 kΩ, `1502` = 15 kΩ.
fn sig3m(v: f64) -> Option<String> {
    if !(v.is_finite() && v > 0.0) {
        return None;
    }
    let exp = v.log10().floor() as i32;
    let m = (v / 10f64.powi(exp - 2)).round() as u32;
    let k = exp - 2;
    if !(100..1000).contains(&m) || !(-3..=6).contains(&k) {
        return None;
    }
    Some(format!("{m}{}", k.rem_euclid(10)))
}

/// Two significant figures and the number of zeros; `R` for the decimal point below 10 Ω (KOA CF: `103` = 10 kΩ, `2R2` = 2.2 Ω,
/// KOA MOSX: `R22` = 0.22 Ω).
fn sig2(v: f64) -> Option<String> {
    if !(v.is_finite() && v > 0.0) {
        return None;
    }
    let exp = v.log10().floor() as i32;
    let m = (v / 10f64.powi(exp - 1)).round() as u32;
    if !(10..100).contains(&m) || (m as f64 * 10f64.powi(exp - 1) / v - 1.0).abs() > 1e-6 {
        return None;
    }
    let digits = format!("{m}");
    Some(match exp {
        e if e >= 1 => format!("{digits}{}", e - 1),
        0 => format!("{}R{}", &digits[..1], &digits[1..]),
        -1 => format!("R{digits}"),
        _ => return None,
    })
}

/// Three significant figures with the unit's letter where the decimal point goes (Vishay CRCW): `1R00` = 1 Ω, `562R` = 562 Ω,
/// `4K75` = 4.75 kΩ, `10K0` = 10 kΩ, `1M00` = 1 MΩ.
fn rkm4(v: f64) -> Option<String> {
    if !(v.is_finite() && v >= 1.0) {
        return None;
    }
    let (scale, letter) = if v >= 1e6 { (1e6, 'M') } else if v >= 1e3 { (1e3, 'K') } else { (1.0, 'R') };
    let x = v / scale;
    let whole = x.log10().floor() as i32 + 1; // 1 to 3 digits before the point
    let m = (x * 10f64.powi(3 - whole)).round() as u32;
    if !(100..1000).contains(&m) {
        return None;
    }
    let digits = format!("{m}");
    let (a, b) = digits.split_at(whole as usize);
    Some(format!("{a}{letter}{b}"))
}

/// The unit's letter at the decimal point with the zeros after it left out (Yageo): `1R` = 1 Ω, `9R76`, `100R`, `4K7` = 4.7 kΩ,
/// `4K75`, `100K`, `1M`, `10M`; below 1 Ω a zero before the `R` (Yageo SQP): `0R1`, `0R22`, `0R015`.
fn rkmt(v: f64) -> Option<String> {
    if v.is_finite() && v > 0.0 && v < 1.0 {
        let exp = v.log10().floor() as i32; // 0.22 → -1, 0.015 → -2
        let m = (v / 10f64.powi(exp - 2)).round() as u32;
        if !(100..1000).contains(&m) {
            return None;
        }
        return Some(format!("0R{}{}", "0".repeat((-exp - 1) as usize), m.to_string().trim_end_matches('0')));
    }
    let full = rkm4(v)?;
    let i = full.find(['R', 'K', 'M'])?;
    let (a, rest) = full.split_at(i);
    let (letter, b) = rest.split_at(1);
    Some(format!("{a}{letter}{}", b.trim_end_matches('0')))
}

/// `10 kΩ`, `4.75 kΩ`, `1 MΩ`, `97.6 Ω`: the value in sentences.
fn value_label(v: f64) -> String {
    let (scale, p) = if v >= 1e6 { (1e6, " MΩ") } else if v >= 1e3 { (1e3, " kΩ") } else if v >= 1.0 { (1.0, " Ω") } else { (1e-3, " mΩ") };
    format!("{}{p}", trim3(v / scale))
}

/// Two significant figures: `0.12`, `2.3`, `48`, `530`.
fn sig2t(x: f64) -> String {
    if !(x.is_finite() && x > 0.0) {
        return "0".into();
    }
    let digits = (1 - x.log10().floor() as i32).max(0) as usize;
    let r = 10f64.powi(x.log10().floor() as i32 - 1);
    let t = format!("{:.digits$}", (x / r).round() * r);
    if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
}

fn trim3(x: f64) -> String {
    let t = format!("{x:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn spice_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn erj() -> &'static SeriesDef {
        by_name("ERJ-3EKF").unwrap()
    }

    #[test]
    fn a_line_holds_its_sizes_small_to_large() {
        let names = |s: &SeriesDef| siblings(s).iter().map(|x| x.size_label()).collect::<Vec<_>>();
        assert_eq!(names(erj()), ["0201", "0402", "0603", "0805"]);
        assert_eq!(line_default(by_name("ERJ-6ENF").unwrap()).series, "ERJ-3EKF");
        // the cement resistors are all leaded: told apart by their power
        assert_eq!(names(by_name("SQP500").unwrap()), ["2W", "3W", "5W", "7W", "10W", "15W", "20W", "25W", "30W", "40W"]);
        // a series alone
        assert_eq!(names(by_name("CF1/4").unwrap()).len(), 1);
        // every series of a line by one maker, and its default in it
        for s in bundled() {
            assert!(siblings(s).iter().any(|x| x.series == s.series), "{}", s.series);
            assert!(siblings(s).iter().any(|x| x.series == line_default(s).series), "{}", s.series);
        }
    }

    #[test]
    fn the_part_number_carries_the_value_the_way_the_data_sheet_explains() {
        // data sheet: "1002 → 10 kΩ", "Decimal point is expressed by R"
        let s = erj();
        assert_eq!(s.part_name(10_000.0), "ERJ-3EKF1002V");
        assert_eq!(s.part_name(10.0), "ERJ-3EKF10R0V");
        assert_eq!(s.part_name(97.6), "ERJ-3EKF97R6V");
        assert_eq!(s.part_name(100.0), "ERJ-3EKF1000V");
        assert_eq!(s.part_name(4_750.0), "ERJ-3EKF4751V");
        assert_eq!(s.part_name(1e6), "ERJ-3EKF1004V");
    }

    /// Yageo's cement resistors: the value as Yageo writes it (`0R1`, `0R015`, `4K7`), every value back to its own name,
    /// the power curve from the data sheet (100 % to 40 ℃, 0 at 275 ℃) and √(P·R) up to the element voltage.
    #[test]
    fn sqp_cement_resistors_carry_their_value_power_and_voltage() {
        let s = by_name("SQP500").unwrap();
        assert_eq!(s.part_name(0.1), "SQP500JB-0R1");
        assert_eq!(s.part_name(0.015), "SQP500JB-0R015");
        assert_eq!(s.part_name(0.22), "SQP500JB-0R22");
        assert_eq!(s.part_name(22.0), "SQP500JB-22R");
        assert_eq!(s.part_name(4_700.0), "SQP500JB-4K7");
        let v = s.values();
        assert_eq!((v.first(), v.last()), (Some(&0.015), Some(&1e6)));
        for &x in &v {
            assert_eq!(member(&s.part_name(x)).map(|(_, y)| y), Some(x));
        }
        assert_eq!((s.derate_from_c, s.derate_zero_c), (40.0, 275.0));
        assert!((s.rated_voltage(10.0) - 50f64.sqrt()).abs() < 1e-9 && s.rated_voltage(1e5) == 350.0);
        assert_eq!(by_name("SQP200").unwrap().derate_from_c, 70.0);
        let p = s.part(10.0);
        assert!(p.description.contains("巻線") && p.description.contains("NSP"), "{}", p.description);
    }

    /// The low values for current sensing: Yageo PT chips (the 7W high-power reel, 100 mΩ to under 1 Ω) in six sizes, and KOA
    /// MOSX leaded metal oxide (0.1 to 9.1 Ω) in three powers, with the part numbers as the maker writes them, the rated powers
    /// of the maker's part pages and the land of Yageo's mounting table.
    #[test]
    fn low_value_resistors_carry_the_makers_numbers_and_powers() {
        let pt = |size: &str| by_name(&format!("PT{size}")).unwrap();
        assert_eq!(pt("0603").part_name(0.22), "PT0603FR-7W0R22L");
        assert_eq!(pt("0805").part_name(0.102), "PT0805FR-7W0R102L");
        assert_eq!(pt("2512").part_name(0.1), "PT2512FK-7W0R1L");
        for (size, p, n) in [("0402", 0.125, 114), ("0603", 0.2, 114), ("0805", 0.25, 114), ("1206", 0.5, 114), ("2010", 1.0, 24), ("2512", 2.0, 24)] {
            let s = pt(size);
            assert_eq!((s.p_max, s.values().len()), (p, n), "PT{size}");
            assert_eq!(s.values().first(), Some(&0.1), "PT{size}");
        }
        // 0.1 Ω itself has the wider coefficient in the larger sizes
        assert_eq!((pt("1206").tc_at(0.1), pt("1206").tc_at(0.22)), (100.0, 75.0));
        let pad = &serde_json::to_value(&pt("2512").package).unwrap()["pads"][1];
        assert_eq!((pad["x"].as_f64(), pad["w"].as_f64(), pad["h"].as_f64()), (Some(3.1), Some(1.8), Some(4.0)), "A 8.0, B 4.4, C 1.8, D 4.0 mm");
        assert_eq!(line_default(pt("2512")).series, "PT0603");

        let mos = by_name("MOSX1/2").unwrap();
        assert_eq!(mos.part_name(0.22), "MOSX1/2CT52AR22J");
        assert_eq!(by_name("MOSX2").unwrap().part_name(0.1), "MOSX2CT52AR10J");
        assert_eq!(by_name("MOSX1").unwrap().part_name(4.7), "MOSX1CT52A4R7J");
        let v = mos.values();
        assert_eq!((v.len(), v.first(), v.last()), (48, Some(&0.1), Some(&9.1)));
        for s in ["PT0402", "PT2512", "MOSX1/2", "MOSX2"] {
            let s = by_name(s).unwrap();
            for &x in &s.values() {
                assert_eq!(member(&s.part_name(x)).map(|(_, y)| y), Some(x), "{}", s.part_name(x));
            }
        }
        assert_eq!(siblings(mos).iter().map(|x| x.size_label()).collect::<Vec<_>>(), ["0.5W", "1W", "2W"]);
        let r = by_name("MOSX2").unwrap().part(0.22);
        assert!((r.ratings.unwrap().v_max.unwrap() - 0.44f64.sqrt()).abs() < 1e-9);
    }

    /// Vishay NFR25 / NFR25H: the unified part number writes three figures and a multiplier digit (7 = 10^-3 … 2 = 10^2), the
    /// E24 values from 0.22 Ω to 15 kΩ, each value takes the fusing graph of its range (a value on the edge of two graphs the
    /// first), and the formula laid on each graph stays inside the graph's band all along it.
    #[test]
    fn vishay_nfr25_fusible_resistors_follow_their_fusing_graphs() {
        let s = by_name("NFR25").unwrap();
        assert_eq!(s.part_name(0.22), "NFR2500002207JA100", "the data sheet's example");
        assert_eq!(s.part_name(4.7), "NFR2500004708JA100");
        assert_eq!(s.part_name(10.0), "NFR2500001009JA100");
        assert_eq!(s.part_name(1_000.0), "NFR2500001001JA100");
        assert_eq!(s.part_name(15_000.0), "NFR2500001502JA100");
        assert_eq!(by_name("NFR25H").unwrap().part_name(10.0), "NFR25H0001009JA100");
        let v = s.values();
        assert_eq!((v.len(), v.first(), v.last()), (117, Some(&0.22), Some(&15_000.0)));
        for &x in &v {
            assert_eq!(member(&s.part_name(x)).map(|(_, y)| y), Some(x));
        }
        let f = s.fusing.as_ref().unwrap();
        assert_eq!(f.band(1.0).unwrap().max, 1.0);
        assert_eq!(f.band(15.0).unwrap().max, 15.0);
        assert_eq!(f.band(16.0).unwrap().min, 15.0);
        assert_eq!((s.tc_at(15.0), s.tc_at(16.0)), (200.0, 100.0));
        for name in ["NFR25", "NFR25H"] {
            let f = by_name(name).unwrap().fusing.as_ref().unwrap();
            for b in &f.bands {
                let (lo, hi) = b.span();
                assert!(b.p0 < lo && b.p0 >= 0.74 * b.start, "{name} {}: p0 {} W", b.min, b.p0);
                for k in 0..=20 {
                    let p = lo + (hi - lo) * k as f64 / 20.0;
                    let (short, long) = b.band_at(p).unwrap();
                    let t = b.time(p).unwrap();
                    assert!(t > short * 0.95 && t < long * 1.05, "{name} {}: {p} W opens in {t} s, the band {short}..{long} s", b.min);
                }
            }
        }
        // the model's numbers come from the value's graph, and the description says what the part is for
        let p = s.part(10.0);
        let text = &p.sim.as_ref().unwrap().text;
        let b = f.band(10.0).unwrap();
        assert!(text.contains(&format!(">{}, 0.95*pow(", b.p0)) && text.contains(&format!("/{}, -V(x)/15)", b.a)), "{text}");
        assert!(text.contains("R1 m n 10") && text.contains("* spread R1 9.5 10.5"), "{text}");
        assert!(p.description.contains("ヒューズ抵抗") && p.description.contains("焼き切れて"), "{}", p.description);
        assert!(!p.has_errors(), "{:?}", p.validate());
        // an ordinary resistor series has no fusing
        assert!(erj().fusing.is_none() && !erj().part(1e4).sim.unwrap().text.contains("Bq"));
    }

    #[test]
    fn the_values_are_e24_and_e96_from_10_ohms_to_1_megohm() {
        let v = erj().values();
        assert_eq!(v.first(), Some(&10.0));
        assert_eq!(v.last(), Some(&1e6));
        // E96 has 96 values a decade; E24 shares only 1.0, 1.1, 1.3, 1.5, 2.0 and 7.5 with it and adds 18: 114 a decade
        let decade = v.iter().filter(|&&x| (1000.0..10_000.0).contains(&x)).count();
        assert_eq!(decade, 114);
        assert_eq!(v.len(), 114 * 5 + 1);
        for x in [4700.0, 4750.0, 10.2, 1200.0, 976_000.0] {
            assert!(v.iter().any(|&y| (y - x).abs() < 1e-6), "{x} missing");
        }
        // every name is distinct and comes back to its value
        for &x in &v {
            assert_eq!(member(&erj().part_name(x)).map(|(_, y)| y), Some(x));
        }
    }

    #[test]
    fn every_part_is_valid_and_simulates_its_value_with_the_tolerance_as_a_spread() {
        for d in erj().expand() {
            let issues = d.validate();
            assert!(issues.iter().all(|i| !i.error), "{}: {issues:?}", d.name);
        }
        let d = erj().part(4_700.0);
        let sim = d.sim.as_ref().unwrap();
        assert!(sim.text.contains("R1 1 2 4.7k"), "{}", sim.text);
        assert!(sim.text.contains("* spread R1 4.653k 4.747k resistance"), "{}", sim.text);
        // 0.1 W into 4.7 kΩ is 21.7 V, below the limiting element voltage
        let r = d.ratings.as_ref().unwrap();
        assert!((r.v_max.unwrap() - 21.679).abs() < 0.01, "{:?}", r.v_max);
        assert_eq!(erj().part(1e6).ratings.unwrap().v_max, Some(75.0));
        // the data sheet's derating line reaches the temperature check: power falls from 70 C to nothing at 155 C
        let rt = erj().part(1e3).ratings.unwrap();
        assert_eq!((rt.derate_from, rt.t_max), (Some(70.0), Some(155.0)));
        assert_eq!(d.footprint().unwrap().pads.len(), 2);
    }

    #[test]
    fn the_land_pattern_is_the_middle_of_panasonics_recommendation() {
        // a (gap) 0.7 to 0.9, b (overall) 2.0 to 2.2, c (width) 0.8 to 1.0 mm
        let fp = erj().part(10_000.0).footprint().unwrap();
        let (l, r) = (&fp.pads[0], &fp.pads[1]);
        let (lw, lh) = l.shape.size();
        let (rw, _) = r.shape.size();
        let gap = (r.pos.x - rw / 2.0) - (l.pos.x + lw / 2.0);
        let overall = (r.pos.x + rw / 2.0) - (l.pos.x - lw / 2.0);
        assert!((gap - 0.8).abs() < 1e-9, "{gap}");
        assert!((overall - 2.1).abs() < 1e-9, "{overall}");
        assert!((lh - 0.9).abs() < 1e-9);
    }

    #[test]
    fn the_other_sizes_follow_the_data_sheets_ratings_and_land_patterns() {
        // (series, 10 kΩ part, values, rated power, limiting voltage, gap a, overall b, width c of the land pattern)
        let table = [
            ("ERJ-1GJF", "ERJ-1GJF1002C", 571, 0.05, 25.0, 0.35, 0.85, 0.30),
            ("ERJ-2RKF", "ERJ-2RKF1002X", 571, 0.1, 50.0, 0.55, 1.5, 0.5),
            ("ERJ-3EKF", "ERJ-3EKF1002V", 571, 0.1, 75.0, 0.8, 2.1, 0.9),
            // 10 Ω to 2.2 MΩ: 37 values from 1 MΩ up (E96 2.21 M is above the range)
            ("ERJ-6ENF", "ERJ-6ENF1002V", 607, 0.125, 150.0, 1.2, 3.5, 1.15),
        ];
        let mut names = std::collections::HashSet::new();
        for (series, ten_k, count, p, v, a, b, c) in table {
            let s = by_name(series).unwrap();
            assert_eq!(s.part_name(10_000.0), ten_k);
            assert_eq!(s.values().len(), count, "{series}");
            let d = s.part(1e6);
            let r = d.ratings.as_ref().unwrap();
            assert_eq!(r.p_max, Some(p));
            assert!((r.v_max.unwrap() - (p * 1e6_f64).sqrt().min(v)).abs() < 1e-9, "{series}");
            let fp = d.footprint().unwrap();
            let (l, rt) = (&fp.pads[0], &fp.pads[1]);
            let (w, h) = l.shape.size();
            assert!(((rt.pos.x - w / 2.0) - (l.pos.x + w / 2.0) - a).abs() < 1e-9, "{series} gap");
            assert!(((rt.pos.x + w / 2.0) - (l.pos.x - w / 2.0) - b).abs() < 1e-9, "{series} overall");
            assert!((h - c).abs() < 1e-9, "{series} width");
            for x in s.values() {
                assert!(names.insert(s.part_name(x)), "{} twice", s.part_name(x));
            }
        }
        assert_eq!(by_name("ERJ-6ENF").unwrap().values().last(), Some(&2.2e6));
    }

    #[test]
    fn koa_rk73h_follows_its_ratings_table_by_value_range() {
        // (series, 10 kΩ part, rated voltage limit, gap A, overall B, width C of Appendix B)
        let table = [
            ("RK73H1E", "RK73H1ETTP1002F", 75.0, 0.5, 1.3, 0.3),
            ("RK73H1J", "RK73H1JTTD1002F", 75.0, 1.0, 2.0, 0.6),
            ("RK73H2A", "RK73H2ATTD1002F", 150.0, 1.3, 2.5, 1.05),
            ("RK73H2B", "RK73H2BTTD1002F", 200.0, 2.2, 4.0, 1.4),
        ];
        for (series, ten_k, v, a, b, c) in table {
            let s = by_name(series).unwrap();
            assert_eq!(s.part_name(10_000.0), ten_k);
            // 1.0 Ω to 10 MΩ: seven decades of 114 and 10 MΩ itself
            assert_eq!(s.values().len(), 114 * 7 + 1, "{series}");
            assert_eq!(s.values().first(), Some(&1.0));
            assert_eq!(s.part_name(1.0), ten_k.replace("1002F", "1R00F"));
            assert_eq!(s.rated_voltage(1e7), v);
            // ±100 ppm/K from 10 Ω to 1 MΩ, ±200 below
            assert_eq!(s.tc_at(10_000.0), 100.0);
            assert_eq!(s.tc_at(4.7), 200.0);
            let fp = s.part(1000.0).footprint().unwrap();
            let (l, r) = (&fp.pads[0], &fp.pads[1]);
            let (w, h) = l.shape.size();
            assert!(((r.pos.x - w / 2.0) - (l.pos.x + w / 2.0) - a).abs() < 1e-9, "{series} gap");
            assert!(((r.pos.x + w / 2.0) - (l.pos.x - w / 2.0) - b).abs() < 1e-9, "{series} overall");
            assert!((h - c).abs() < 1e-9, "{series} width");
        }
        // above 1 MΩ: ±200 in 0603, ±400 in 0805; in 1206 ±200 to 5.6 MΩ and ±400 from 5.62 MΩ
        assert_eq!(by_name("RK73H1J").unwrap().tc_at(2.2e6), 200.0);
        assert_eq!(by_name("RK73H2A").unwrap().tc_at(2.2e6), 400.0);
        assert_eq!(by_name("RK73H2B").unwrap().tc_at(5.6e6), 200.0);
        assert_eq!(by_name("RK73H2B").unwrap().tc_at(5.62e6), 400.0);
        // 0603 is 0.125 W up to 1 kΩ and 0.1 W above, and the part says so
        let j = by_name("RK73H1J").unwrap();
        assert_eq!(j.power_at(1000.0), 0.125);
        assert_eq!(j.power_at(1020.0), 0.1);
        assert_eq!(j.part(470.0).ratings.unwrap().p_max, Some(0.125));
        assert!(j.part(4.7).description.contains("±200 ppm/K"));
    }

    #[test]
    fn koa_cf_and_mf_are_leaded_and_follow_their_data_sheets() {
        let cf = by_name("CF1/4").unwrap();
        // two significant figures and the zeros, R for the point below 10 Ω (the data sheet's "103")
        assert_eq!(cf.part_name(10_000.0), "CF1/4CT52A103J");
        assert_eq!(cf.part_name(2.2), "CF1/4CT52A2R2J");
        assert_eq!(cf.part_name(51.0), "CF1/4CT52A510J");
        assert_eq!(cf.part_name(5.1e6), "CF1/4CT52A515J");
        // E24 from 2.2 Ω to 5.1 MΩ: 16 values up to 9.1 Ω, five decades of 24, 18 from 1 MΩ to 5.1 MΩ
        assert_eq!(cf.values().len(), 16 + 24 * 5 + 18);
        // the coefficient as the data sheet writes it, by range
        assert_eq!(cf.tc_label(4700.0), "+350〜−450");
        assert_eq!(cf.tc_label(470_000.0), "0〜−1000");
        assert!(cf.part(1.5e6).description.contains("0〜−1300 ppm/K"));
        assert_eq!(cf.rated_voltage(1e6), 300.0);
        let mf = by_name("MF1/4D").unwrap();
        assert_eq!(mf.part_name(10_000.0), "MF1/4DCT52A1002F");
        assert_eq!(mf.part_name(10.0), "MF1/4DCT52A10R0F");
        assert_eq!(mf.values().len(), 114 * 5 + 38);
        assert_eq!(mf.values().last(), Some(&2.21e6));
        assert_eq!(mf.tc_label(1e5), "±100");
        for s in [cf, mf] {
            for d in s.expand() {
                assert!(d.validate().iter().all(|i| !i.error), "{}: {:?}", d.name, d.validate());
            }
            let fp = s.part(1000.0).footprint().unwrap();
            // through holes 10.16 mm apart, a 0.9 mm drill in a 1.7 mm pad; the body drawn 6.8 × 2.6 mm
            assert_eq!(fp.pads.iter().map(|p| p.drill).collect::<Vec<_>>(), vec![Some(0.9), Some(0.9)]);
            assert!((fp.pads[1].pos.x - fp.pads[0].pos.x - 10.16).abs() < 1e-9);
            let b = fp.body.as_ref().unwrap();
            assert_eq!((b.w, b.h), (6.8, 2.6));
        }
    }

    #[test]
    fn rohm_mcrs_follows_its_data_sheets() {
        // (series, 10 kΩ part, values, rated power, limiting voltage, gap A, overall B, width C of the application note)
        let table = [
            ("MCR01S", "MCR01SMQPF1002", 24 + 114 * 6 + 1, 0.1, 75.0, 0.5, 1.3, 0.5),
            ("MCR03S", "MCR03SEQPF1002", 24 + 114 * 6 + 1, 0.125, 150.0, 1.0, 2.0, 0.8),
            ("MCR10S", "MCR10SEQPF1002", 24 + 114 * 5 + 37, 0.25, 200.0, 1.2, 2.6, 1.15),
            ("MCR18S", "MCR18SEQPF1002", 24 + 114 * 5 + 37, 0.4, 200.0, 2.2, 4.0, 1.5),
        ];
        for (series, ten_k, count, p, v, a, b, c) in table {
            let s = by_name(series).unwrap();
            assert_eq!(s.part_name(10_000.0), ten_k);
            assert_eq!(s.part_name(10.0), ten_k.replace("1002", "10R0"));
            // 1 Ω to 9.1 Ω: the special code L, only E24, ±250 ppm/K
            assert_eq!(s.part_name(4.7), ten_k.replace("1002", "L4R70"));
            assert_eq!((s.tc_at(4.7), s.tc_at(10.0)), (250.0, 100.0));
            assert!(s.makes(9.1) && !s.makes(9.09) && s.makes(90.9));
            assert_eq!(s.values().len(), count, "{series}");
            assert_eq!(s.power_at(1000.0), p);
            assert_eq!(s.rated_voltage(1e6), (p * 1e6_f64).sqrt().min(v));
            let fp = s.part(1000.0).footprint().unwrap();
            let (l, r) = (&fp.pads[0], &fp.pads[1]);
            let (w, h) = l.shape.size();
            assert!(((r.pos.x - w / 2.0) - (l.pos.x + w / 2.0) - a).abs() < 1e-9, "{series} gap");
            assert!(((r.pos.x + w / 2.0) - (l.pos.x - w / 2.0) - b).abs() < 1e-9, "{series} overall");
            assert!((h - c).abs() < 1e-9, "{series} width");
            for d in s.expand() {
                assert!(d.validate().iter().all(|i| !i.error), "{}", d.name);
            }
        }
    }

    #[test]
    fn vishay_crcw_writes_the_value_with_its_unit_letter() {
        let s = by_name("CRCW0603").unwrap();
        // the data sheet's examples: 562R = 562 Ω (CRCW0603562RFKEA), 10R = 10 Ω, 1M = 1 MΩ
        assert_eq!(s.part_name(562.0), "CRCW0603562RFKEA");
        assert_eq!(s.part_name(10.0), "CRCW060310R0FKEA");
        assert_eq!(s.part_name(1.0), "CRCW06031R00FKEA");
        assert_eq!(s.part_name(4750.0), "CRCW06034K75FKEA");
        assert_eq!(s.part_name(10_000.0), "CRCW060310K0FKEA");
        assert_eq!(s.part_name(1e6), "CRCW06031M00FKEA");
        assert_eq!(s.part_name(1e7), "CRCW060310M0FKEA");
        assert_eq!(by_name("CRCW0402").unwrap().part_name(10_000.0), "CRCW040210K0FKED");
        // (series, values, standard power, voltage, gap G, overall Z, width X of the reflow pads)
        let table = [
            ("CRCW0402", 0.063, 50.0, 0.45, 1.65, 0.6),
            ("CRCW0603", 0.1, 75.0, 0.75, 2.25, 1.0),
            ("CRCW0805", 0.125, 150.0, 1.0, 2.9, 1.45),
            ("CRCW1206", 0.25, 200.0, 1.5, 3.6, 1.8),
        ];
        for (series, p, v, g, z, x) in table {
            let s = by_name(series).unwrap();
            assert_eq!(s.values().len(), 114 * 7 + 1, "{series}");
            assert_eq!(s.power_at(1000.0), p);
            assert_eq!(s.rated_voltage(1e7), v);
            let fp = s.part(1000.0).footprint().unwrap();
            let (l, r) = (&fp.pads[0], &fp.pads[1]);
            let (w, h) = l.shape.size();
            assert!(((r.pos.x - w / 2.0) - (l.pos.x + w / 2.0) - g).abs() < 1e-9, "{series} gap");
            assert!(((r.pos.x + w / 2.0) - (l.pos.x - w / 2.0) - z).abs() < 1e-9, "{series} overall");
            assert!((h - x).abs() < 1e-9, "{series} width");
            for d in s.expand() {
                assert!(d.validate().iter().all(|i| !i.error), "{}", d.name);
            }
        }
    }

    #[test]
    fn yageo_ac_writes_the_value_as_its_data_sheet_does() {
        let s = by_name("AC0402").unwrap();
        // the data sheet's ordering example: AC0402FR-07100KL is 100 kΩ ±1 %; and its coding table
        assert_eq!(s.part_name(100_000.0), "AC0402FR-07100KL");
        for (v, code) in [(1.0, "1R"), (1.5, "1R5"), (9.76, "9R76"), (10.0, "10R"), (97.6, "97R6"), (100.0, "100R"), (976.0, "976R"), (1000.0, "1K"), (9760.0, "9K76"), (4700.0, "4K7"), (1e6, "1M"), (1e7, "10M")] {
            assert_eq!(s.part_name(v), format!("AC0402FR-07{code}L"), "{v}");
        }
        // (series, rated power, working voltage, gap B, overall A, width D of the reflow footprint)
        let table = [
            ("AC0402", 0.0625, 50.0, 0.5, 1.5, 0.6),
            ("AC0603", 0.1, 75.0, 0.8, 2.6, 0.8),
            ("AC0805", 0.125, 150.0, 1.2, 3.0, 1.2),
            ("AC1206", 0.25, 200.0, 2.2, 4.2, 1.5),
        ];
        for (series, p, v, b, a, d) in table {
            let s = by_name(series).unwrap();
            assert_eq!(s.values().len(), 114 * 7 + 1, "{series}");
            assert_eq!(s.power_at(1000.0), p);
            assert_eq!(s.rated_voltage(1e7), v);
            // ±200 ppm/K below 10 Ω, ±100 from 10 Ω
            assert_eq!((s.tc_at(4.7), s.tc_at(10.0)), (200.0, 100.0));
            let fp = s.part(1000.0).footprint().unwrap();
            let (l, r) = (&fp.pads[0], &fp.pads[1]);
            let (w, h) = l.shape.size();
            assert!(((r.pos.x - w / 2.0) - (l.pos.x + w / 2.0) - b).abs() < 1e-9, "{series} gap");
            assert!(((r.pos.x + w / 2.0) - (l.pos.x - w / 2.0) - a).abs() < 1e-9, "{series} overall");
            assert!((h - d).abs() < 1e-9, "{series} width");
            for part in s.expand() {
                assert!(part.validate().iter().all(|i| !i.error), "{}", part.name);
            }
        }
    }

    /// The precision thin film series (2026-11-23): Yageo RT writes the value as AC does; Susumu RG writes an E-24 value in three
    /// digits and an E-96 one in four; both ±0.1 % and ±25 ppm/K, RG's power down from 85 °C.
    #[test]
    fn precision_thin_film_series() {
        let rt = by_name("RT0603").unwrap();
        assert_eq!((rt.part_name(10e3), rt.part_name(56.0)), ("RT0603BRD0710KL".to_string(), "RT0603BRD0756RL".to_string()));
        assert_eq!((rt.tolerance_pct, rt.tc_ppm, rt.power_at(1e3)), (0.1, 25.0, 0.1));
        let rg = by_name("RG1608").unwrap();
        assert_eq!((rg.part_name(1e3), rg.part_name(1.02e3), rg.part_name(47.0), rg.part_name(49.9)), ("RG1608P-102-B-T5".to_string(), "RG1608P-1021-B-T5".to_string(), "RG1608P-470-B-T5".to_string(), "RG1608P-49R9-B-T5".to_string()));
        assert_eq!((rg.values.min, rg.values.max, rg.derate_from_c), (47.0, 1e6, 85.0));
        for s in ["RT0402", "RT0603", "RT0805", "RG1005", "RG1608", "RG2012"].map(|n| by_name(n).unwrap()) {
            for part in s.expand() {
                assert!(part.validate().iter().all(|i| !i.error), "{}", part.name);
            }
        }
    }

    #[test]
    fn makes_agrees_with_the_list_of_values() {
        for s in bundled() {
            let vals = s.values();
            for &v in &vals {
                assert!(s.makes(v), "{} {v}", s.series);
            }
            for v in [0.5, 4.8e3, 1.234e4, s.values.max * 1.5, s.values.min * 0.9] {
                assert_eq!(s.makes(v), vals.iter().any(|x| (x / v - 1.0).abs() < 5e-4), "{} {v}", s.series);
            }
        }
    }

    #[test]
    fn every_bundled_part_name_is_used_once() {
        let mut names = std::collections::HashSet::new();
        for d in bundled_parts() {
            assert!(names.insert(d.name.clone()), "{} twice", d.name);
            assert_eq!(member(&d.name).map(|(s, v)| s.part_name(v)), Some(d.name.clone()));
        }
    }

    /// KOA RK73H in 0201 and from 1210 up: the ratings table's power, voltage and values, and a land calculated from the sizes.
    #[test]
    fn koa_rk73h_in_the_other_sizes() {
        // (series, 10 kΩ part, power, voltage, power falls from, gap, overall, width)
        let table = [
            ("RK73H1H", "RK73H1HTTCM1002F", 0.05, 25.0, 70.0, 0.31, 1.06, 0.36),
            ("RK73H2E", "RK73H2ETTD1002F", 0.5, 200.0, 70.0, 2.1, 4.11, 2.81),
            ("RK73HW2H", "RK73HW2HTTE1002F", 0.75, 200.0, 70.0, 3.5, 5.91, 2.71),
            ("RK73HW3A", "RK73HW3ATTE1002F", 1.0, 200.0, 70.0, 4.8, 7.21, 3.31),
            ("RK73HW3A2", "RK73HW3A2TTE1002F", 2.0, 200.0, 95.0, 4.8, 7.21, 3.31),
        ];
        for (series, ten_k, p, v, from, a, b, c) in table {
            let s = by_name(series).unwrap();
            assert_eq!((s.part_name(10_000.0).as_str(), s.power_at(1e3), s.rated_voltage(1e7), s.derate_from_c), (ten_k, p, v, from));
            let fp = s.part(1000.0).footprint().unwrap();
            let (l, r) = (&fp.pads[0], &fp.pads[1]);
            let (w, h) = l.shape.size();
            assert!(((r.pos.x - l.pos.x) - w - a).abs() < 1e-9 && ((r.pos.x - l.pos.x) + w - b).abs() < 1e-9 && (h - c).abs() < 1e-9, "{series}");
        }
        // 0201 below 10 Ω and above 1 MΩ: only E24
        let s = by_name("RK73H1H").unwrap();
        assert!(s.makes(1.0) && s.makes(9.1) && !s.makes(9.09) && s.makes(1.02e3) && s.makes(1e6) && !s.makes(1.02e6) && s.makes(1.1e6));
        assert_eq!(s.values().len(), 24 + 114 * 5 + 24 + 1);
        assert_eq!((s.tc_at(4.7), s.tc_at(1e3)), (400.0, 200.0));
        // the two 2512 ones are told apart by their power on the size drum
        assert_eq!(siblings(s).iter().map(|x| x.size_label()).collect::<Vec<_>>(), ["0201", "0402", "0603", "0805", "1206", "1210", "2010", "2512 1W", "2512 2W"]);
    }

    /// The larger leaded ones: KOA's half watt carbon and metal film, Yageo's 15 to 40 W cement and its non-inductive NSP.
    #[test]
    fn half_watt_and_large_cement_resistors() {
        // (series, a value, its part number, power, voltage limit, first and last value, hole pitch)
        let table = [
            ("CFS1/2", 4.7e3, "CFS1/2CT52A472J", 0.5, 350.0, 1.0, 5.1e6, 10.16),
            ("CFB1/2", 4.7e3, "CFB1/2CT52A472J", 0.5, 400.0, 2.2, 5.1e6, 15.24),
            ("MF1/4L", 4.7, "MF1/4LCT52A4R70F", 0.25, 250.0, 1.0, 10.0, 10.16),
            ("MF1/2D", 4.7e3, "MF1/2DCT52A4701F", 0.5, 350.0, 10.0, 5.11e6, 15.24),
            ("MF1/2L", 4.7, "MF1/2LCT52A4R70F", 0.5, 350.0, 1.0, 10.0, 15.24),
            ("SQP15A", 22.0, "SQP15AJB-22R", 15.0, 500.0, 0.1, 680.0, 53.34),
            ("SQP20A", 22.0, "SQP20AJB-22R", 20.0, 500.0, 0.15, 1000.0, 71.12),
            ("SQP25A", 22.0, "SQP25AJB-22R", 25.0, 1000.0, 0.15, 1000.0, 71.12),
            ("SQP30A", 22.0, "SQP30AJB-22R", 30.0, 1000.0, 0.15, 1000.0, 86.36),
            ("SQP40A", 22.0, "SQP40AJB-22R", 40.0, 1000.0, 0.15, 1000.0, 99.06),
            ("NSP200", 0.1, "NSP200JB-0R1", 2.0, 0.0, 0.082, 10.0, 22.86),
            ("NSP500", 0.1, "NSP500JB-0R1", 5.0, 0.0, 0.03, 39.0, 27.94),
            ("NSP10A", 22.0, "NSP10AJB-22R", 10.0, 0.0, 0.27, 100.0, 53.34),
            ("NSP40A", 22.0, "NSP40AJB-22R", 40.0, 0.0, 0.36, 160.0, 99.06),
        ];
        for (series, v, name, p, limit, lo, hi, pitch) in table {
            let s = by_name(series).unwrap_or_else(|| panic!("{series}"));
            assert_eq!((s.part_name(v).as_str(), s.power_at(v), s.v_limit), (name, p, limit));
            let vals = s.values();
            assert_eq!((vals[0], vals[vals.len() - 1]), (lo, hi), "{series}");
            let part = s.part(v);
            assert!(part.validate().iter().all(|i| !i.error), "{series}: {:?}", part.validate());
            let fp = part.footprint().unwrap();
            assert!((fp.pads[1].pos.x - fp.pads[0].pos.x - pitch).abs() < 1e-9, "{series} {}", fp.pads[1].pos.x - fp.pads[0].pos.x);
            // the body fits between the holes
            assert!(fp.body.as_ref().unwrap().w + 2.0 < pitch, "{series}");
        }
        // the 15 W and larger ones give their power only up to 25 °C
        assert_eq!((by_name("SQP15A").unwrap().derate_from_c, by_name("NSP700").unwrap().derate_from_c), (25.0, 40.0));
        assert_eq!(siblings(by_name("NSP200").unwrap()).len(), 10);
    }

    /// The larger ROHM shunts are on GMR50's row: 7 W (17 values) and 10 W (4 values) up to 70 °C at the terminal.
    #[test]
    fn rohm_gmr100_and_gmr320() {
        let (a, b) = (by_name("GMR100").unwrap(), by_name("GMR320").unwrap());
        assert_eq!((a.values().len(), b.values().len()), (17, 4));
        assert_eq!((a.part_name(0.0062).as_str(), a.part_name(0.05).as_str(), b.part_name(0.1).as_str()), ("GMR100HJAFT6L20", "GMR100HJBAFBR050", "GMR320HJCFAR100"));
        assert_eq!((a.tc_label(0.005).as_str(), a.tc_label(0.01).as_str(), b.tc_label(0.01).as_str()), ("0〜+50", "±20", "±25"));
        assert!((a.rated_voltage(0.01) - 0.07f64.sqrt()).abs() < 1e-12);
        assert_eq!(siblings(a).iter().map(|s| s.size_label()).collect::<Vec<_>>(), ["2010", "2512", "2817"]);
        for s in [a, b] {
            for d in s.expand() {
                assert!(d.validate().iter().all(|i| !i.error), "{}", d.name);
            }
        }
    }

    /// ROHM GMR50: 18 values from 5 mΩ to 220 mΩ, each its own part number (the product code JA・JB・JC by the range, the custom
    /// code A on some, the special code by the value), no limiting element voltage (√(P·R) only).
    #[test]
    fn a_series_in_listed_values_names_each_by_its_own_part_number() {
        let s = by_name("GMR50").unwrap();
        assert_eq!(s.values().len(), 18);
        assert_eq!(s.part_name(0.005), "GMR50HJAAFD5L00");
        assert_eq!(s.part_name(0.05), "GMR50HJBAFBR050");
        assert_eq!(s.part_name(0.22), "GMR50HJCFIR220");
        assert!(s.makes(0.04) && !s.makes(0.043) && !s.makes(0.0051));
        assert_eq!(s.nearest(0.045), Some((0.047, false)));
        assert_eq!(member("GMR50HJBFER015").map(|(_, v)| v), Some(0.015));
        assert!((s.rated_voltage(0.1) - (0.4f64).sqrt()).abs() < 1e-12);
        assert_eq!(s.tc_label(0.005), "0〜+25");
        assert_eq!(s.tc_label(0.01), "±25");
        assert_eq!(s.range_text(), "18 個の値 (5 mΩ〜220 mΩ)");
        let p = s.part(0.015);
        assert_eq!(p.value.as_deref(), Some("15m"));
        assert!(!p.ratings.unwrap().rows.iter().any(|r| r.name == "素子の最高電圧"));
    }

    #[test]
    fn a_value_splits_into_figures_and_a_decade_for_the_drum() {
        assert_eq!(split(4700.0), (470, 3));
        assert_eq!(split(10.0), (100, 1));
        assert_eq!(split(97.6), (976, 1));
        assert_eq!(split(2.2e6), (220, 6));
        assert_eq!(compose(470, 3), 4700.0);
        assert_eq!(compose(102, 1), 10.2);
        assert_eq!(decade_label(1), "×10");
        assert_eq!(decade_label(3), "×1k");
        assert_eq!(decade_label(5), "×100k");
        assert_eq!(decade_label(6), "×1M");
        assert_eq!(decade_label(0), "×1");
        assert_eq!(decade_label(-1), "×0.1");
        assert_eq!(decade_label(-2), "×0.01");
        assert_eq!(mantissas(false).len(), 24);
        assert_eq!(mantissas(true).len(), 114);
        let s = by_name("ERJ-6ENF").unwrap();
        assert_eq!(s.decades(), vec![1, 2, 3, 4, 5, 6]);
        assert!(s.makes(2.2e6) && !s.makes(4.7e6) && !s.makes(4.8e3));
        // every value of every series is on the drum: its figures are in the fine list and its decade in the series' decades
        // (a series made in listed values has buttons instead)
        for s in bundled().iter().filter(|s| s.list.is_empty()) {
            for v in s.values() {
                let (m, d) = split(v);
                assert!(mantissas(true).contains(&m) && s.decades().contains(&d), "{v}");
                assert_eq!(compose(m, d), v);
            }
        }
    }

    #[test]
    fn the_expanded_parts_are_the_parts_of_each_value() {
        // `expand` fills a copy of one part; it must give exactly what `part` gives for every value of every series
        for series in bundled() {
            let fast = series.expand();
            let values = series.values();
            assert_eq!(fast.len(), values.len(), "{}", series.series);
            for (p, v) in fast.iter().zip(values) {
                assert_eq!(*p, series.part(v), "{} {v}", series.series);
            }
        }
        assert_eq!(bundled_parts().len(), bundled().iter().map(|s| s.values().len()).sum::<usize>());
    }

    #[test]
    fn values_are_read_as_people_write_them_and_the_nearest_is_offered() {
        assert_eq!(parse_ohms("4.7k"), Some(4700.0));
        assert_eq!(parse_ohms("4k7"), Some(4700.0));
        assert_eq!(parse_ohms("1M"), Some(1e6));
        assert_eq!(parse_ohms("2M2"), Some(2.2e6));
        assert_eq!(parse_ohms("1Meg"), Some(1e6));
        assert_eq!(parse_ohms("100Ω"), Some(100.0));
        assert_eq!(parse_ohms("10R"), Some(10.0));
        assert_eq!(parse_ohms(""), None);
        let s = erj();
        assert_eq!(s.nearest(4700.0), Some((4700.0, true)));
        // 4.8 k is not made: 4.75 k is the nearest, 4.87 k the next one up
        assert_eq!(s.nearest(4800.0), Some((4750.0, false)));
        assert_eq!(s.neighbours(4800.0), (Some(4750.0), Some(4870.0)));
        assert_eq!(s.default_value(), 10_000.0);
    }
}
