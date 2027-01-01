//! Linear regulator (fixed or adjustable) and shunt reference (TL431) models from a data sheet's typ values (M3; the
//! bundled 78xx, 78L05, AMS1117, LM317, MCP1700 and TL431 are made this way). The regulator: a target voltage (the
//! output, with the line regulation through a slow path and the ripple rejection flat) clamped from above by the
//! dropout's ceiling and by the current limit, then the load regulation's resistance; the output current comes from the
//! input, plus the ground current. Was `tools/gen_regulator_models.py`; the text is the same to the character
//! (`tests.rs`). How the bundled ones measure against their data sheets: `docs/models/regulators.md`.

use super::Out;
use super::num::g;
use super::opamp::K4T;
use serde::Deserialize;

/// The output noise as the data sheet gives it.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Noise {
    /// Rms voltage over a band (V, Hz, Hz): taken as flat over it.
    Rms { rms: f64, f_low: f64, f_high: f64 },
    /// Density (V/√Hz).
    Density { density: f64 },
}

impl Noise {
    pub fn density(&self) -> f64 {
        match *self {
            Noise::Rms { rms, f_low, f_high } => rms / (f_high - f_low).sqrt(),
            Noise::Density { density } => density,
        }
    }

    /// The white density and the 1/f corner with the low-frequency noise `lf` too. An rms over a band that the 1/f part
    /// also lifts is solved together with `lf`, so that both data sheet figures hold: rms² = d² (band + fc ln(f_high / f_low))
    /// for each. A density is the white level as it is.
    pub fn with_low_freq(&self, lf: Option<&LowFreqNoise>) -> (f64, Option<f64>) {
        let Some(lf) = lf else { return (self.density(), None) };
        if let Noise::Rms { rms, f_low, f_high } = *self {
            let (a, l) = (f_high - f_low, (f_high / f_low).ln());
            let (b, m) = (lf.f_high - lf.f_low, (lf.f_high / lf.f_low).ln());
            let r = (rms / (lf.pp / 6.6)).powi(2);
            let fc = (a - r * b) / (r * m - l);
            if fc.is_finite() && fc > 0.0 {
                return ((rms * rms / (a + fc * l)).sqrt(), Some(fc));
            }
            return (self.density(), None);
        }
        (self.density(), lf.corner(self.density()))
    }
}

/// The data sheet's low-frequency noise, peak-to-peak over a band (0.1 to 10 Hz): it sets the 1/f corner of the model's
/// noise (`* flicker`), so that 6.6 times its rms over the band (what the noise analysis reports as `out_pp_lf`) is `pp`.
#[derive(Clone, Debug, Deserialize)]
pub struct LowFreqNoise {
    /// Peak-to-peak (V), at the model's output (an op amp's: referred to its input).
    pub pp: f64,
    #[serde(default = "LowFreqNoise::default_low")]
    pub f_low: f64,
    #[serde(default = "LowFreqNoise::default_high")]
    pub f_high: f64,
    /// Where in the data sheet.
    pub from: String,
}

impl LowFreqNoise {
    fn default_low() -> f64 {
        0.1
    }
    fn default_high() -> f64 {
        10.0
    }
    /// The 1/f corner (Hz) that makes a white density `density` (V/√Hz) rising as √(1 + fc/f) give `pp` over the band:
    /// (pp / 6.6)² = density² (f_high − f_low + fc ln(f_high / f_low)). None when the white noise alone is already as large.
    pub fn corner(&self, density: f64) -> Option<f64> {
        let rms = self.pp / 6.6;
        let fc = ((rms / density).powi(2) - (self.f_high - self.f_low)) / (self.f_high / self.f_low).ln();
        (density > 0.0 && fc > 0.0).then_some(fc)
    }
    /// The white density and the corner that keep the density at `f0` (Hz) at `spot` (V/√Hz) and give `pp` over the
    /// band: an op amp's table gives its noise at 1 kHz, where the 1/f rise may still show. Solves
    /// d² (1 + fc / f0) = spot² and d² (f_high − f_low + fc ln(f_high / f_low)) = (pp / 6.6)². When no corner keeps
    /// both (the rise would have to be steeper than 1/f), the spot is taken as white and only `pp` is met.
    pub fn at_spot(&self, spot: f64, f0: f64) -> (f64, Option<f64>) {
        let (b, m) = (self.f_high - self.f_low, (self.f_high / self.f_low).ln());
        let r = (self.pp / 6.6 / spot).powi(2);
        let fc = (r - b) / (m - r / f0);
        if spot > 0.0 && fc.is_finite() && fc > 0.0 && m > r / f0 {
            return (spot / (1.0 + fc / f0).sqrt(), Some(fc));
        }
        (spot, self.corner(spot))
    }

    /// The note: what the model gives over the band.
    pub fn note(&self, density: f64) -> String {
        self.note_with((density, self.corner(density)))
    }

    /// The note for a white density and a corner already found (`Noise::with_low_freq`).
    pub fn note_with(&self, (_, corner): (f64, Option<f64>)) -> String {
        match corner {
            Some(fc) => format!(
                "{}〜{} Hz の雑音 {} p-p ({}): 雑音が {} Hz より下で 1/f に上がる形にして合わせました (ノイズ解析の「0.1〜10 Hz」で見られます)。",
                super::num::g(self.f_low, 3),
                super::num::g(self.f_high, 3),
                super::super::passive::eng(self.pp).replace('u', "µ") + "V",
                self.from,
                super::num::g(fc, 3)
            ),
            None => format!(
                "{}〜{} Hz の雑音 {} p-p ({}) は、平らな雑音だけでほぼ同じになるので、1/f の上がりは入れていません。",
                super::num::g(self.f_low, 3),
                super::num::g(self.f_high, 3),
                super::super::passive::eng(self.pp).replace('u', "µ") + "V",
                self.from
            ),
        }
    }
}

/// The current limit at two input − output differences (V, A), joined by a straight line.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct LimitAt {
    pub diff: f64,
    pub amps: f64,
}

/// A linear regulator's typ values.
#[derive(Clone, Debug, Deserialize)]
pub struct RegulatorSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// Where in the data sheet, for the notes.
    pub cite: String,
    /// Values not in the data sheet's table (read off a figure, assumed), said in the notes; empty: none.
    #[serde(default)]
    pub from_figures: String,
    /// Adjustable (LM317: pins in adj out, `vout` is the reference OUT − ADJ) or fixed (in gnd out).
    #[serde(default)]
    pub adjustable: bool,
    /// A negative regulator (79xx, LM337): the positive model turned over around GND (ADJ), `vout` given as a magnitude.
    #[serde(default)]
    pub negative: bool,
    /// Output (V; adjustable: the reference).
    pub vout: f64,
    /// Output min and max at 25 °C, part to part (V), for the variation analyses.
    #[serde(default)]
    pub vrange: Option<[f64; 2]>,
    /// The data sheet's test input (V); none: 6.25 V.
    #[serde(default)]
    pub vin0: Option<f64>,
    /// The load of the table's output voltage (A; HT7333: 40 mA): the output is `vout` there, `rout` × this higher at no load.
    /// None: `vout` is the output without a load.
    #[serde(default)]
    pub iout0: Option<f64>,
    /// Line regulation dVout/dVin (V/V).
    pub line: f64,
    /// Load regulation as a resistance (Ω).
    pub rout: f64,
    /// Dropout: vdo0 + rdo × I (V, Ω).
    pub vdo0: f64,
    pub rdo: f64,
    /// Ground (quiescent) current (A; fixed regulators).
    #[serde(default)]
    pub iq: f64,
    /// Adjustment pin current, typ and max (A; adjustable regulators).
    #[serde(default)]
    pub iadj: f64,
    #[serde(default)]
    pub iadj_max: f64,
    /// Minimum load current (A; adjustable regulators, said in the notes).
    #[serde(default)]
    pub min_load: Option<f64>,
    pub ilim: [LimitAt; 2],
    /// Ripple rejection (dB) at `rr_f` (Hz); an adjustable regulator's is given with the output set to `rr_vout`.
    pub rr: f64,
    pub rr_f: f64,
    #[serde(default)]
    pub rr_vout: Option<f64>,
    /// None: the data sheet gives no noise (the Torex XC6206's): the model then has none, and its notes say so.
    #[serde(default)]
    pub noise: Option<Noise>,
    /// The output (adjustable: the reference) against the temperature (M8); none: the same at every temperature.
    #[serde(default)]
    pub temp: Option<super::TempCurve>,
    /// Ripple rejection against frequency (Q16), read off the data sheet's graph: points (Hz, dB), at the same output as `rr`.
    /// The model's ripple path is then a shelf fitted to them (and to `rr` at `rr_f`): the table's rejection at low frequencies,
    /// falling 20 dB per decade above a corner towards a floor. Empty: the same at every frequency.
    #[serde(default)]
    pub rr_curve: Vec<[f64; 2]>,
    /// The pins past IN, GND and OUT of an LDO that regulates its SENSE (or ADJ) pin (ADI ADP7142, ADP7118, ADP7102,
    /// ADP7104): EN, a soft start, PG. None: the three-pin model, as the bundled 78xx and kin.
    #[serde(default)]
    pub sense: Option<SensePins>,
    /// The output noise's density against frequency, read off the data sheet's graph: the noise then rises as 1/f
    /// below a corner and falls above the loop's bandwidth (`NoiseCurve::fit`), at the height that keeps `noise`'s rms.
    /// None: flat.
    #[serde(default)]
    pub noise_curve: Option<NoiseCurve>,
}

/// Points of the data sheet's noise density graph (Hz, V/√Hz), at the output the part is made for.
#[derive(Clone, Debug, Deserialize)]
pub struct NoiseCurve {
    pub points: Vec<[f64; 2]>,
    /// Where in the data sheet.
    pub from: String,
}

/// The noise's shape: density(f) = white · √(1 + corner / f) · |a second-order low-pass at `f0` with `q`|.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseShape {
    /// The 1/f corner (Hz); 0: none.
    pub corner: f64,
    /// The low-pass's frequency (Hz) and Q; None: no fall within the graph.
    pub lowpass: Option<(f64, f64)>,
    /// The white density (V/√Hz) that fits the graph's points (before the table's rms sets the height).
    pub white: f64,
}

impl NoiseShape {
    /// The shape alone (1 where it is white and flat).
    pub fn gain(&self, f: f64) -> f64 {
        let mut w = 1.0 + self.corner / f;
        if let Some((f0, q)) = self.lowpass {
            let x = f / f0;
            w /= (1.0 - x * x).powi(2) + (x / q).powi(2);
        }
        w.sqrt()
    }
    /// √∫ gain² df over the band (a log-spaced sum).
    pub fn band(&self, f_low: f64, f_high: f64) -> f64 {
        let n = 2000;
        let mut s = 0.0;
        for k in 0..n {
            let f1 = f_low * (f_high / f_low).powf(k as f64 / n as f64);
            let f2 = f_low * (f_high / f_low).powf((k + 1) as f64 / n as f64);
            s += self.gain((f1 * f2).sqrt()).powi(2) * (f2 - f1);
        }
        s.sqrt()
    }
}

impl NoiseCurve {
    /// The corner, the low-pass and the white level that fit the points best on a log scale (a search over a grid: the
    /// corner 1 Hz to 1 MHz or none, the low-pass 1 kHz to 10 MHz or none, Q 0.2 to 3).
    pub fn fit(&self) -> NoiseShape {
        let pts: Vec<(f64, f64)> = self.points.iter().filter(|q| q[0] > 0.0 && q[1] > 0.0).map(|q| (q[0], q[1].ln())).collect();
        let n = pts.len().max(1) as f64;
        // the logs of the two factors at each point, worked out once: the search then only adds them
        let corners: Vec<f64> = std::iter::once(0.0).chain((0..=120).map(|k| 10f64.powf(k as f64 / 20.0))).collect();
        let qs = [0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.707, 0.8, 0.9, 1.0, 1.1, 1.2, 1.4, 1.6, 1.8, 2.0, 2.5, 3.0];
        let mut lowpasses = vec![None];
        for k in 120..=280 {
            lowpasses.extend(qs.iter().map(|&q| Some((10f64.powf(k as f64 / 40.0), q))));
        }
        let log_of = |s: NoiseShape| -> Vec<f64> { pts.iter().map(|&(f, _)| s.gain(f).ln()).collect() };
        let rise: Vec<Vec<f64>> = corners.iter().map(|&corner| log_of(NoiseShape { corner, lowpass: None, white: 1.0 })).collect();
        let fall: Vec<Vec<f64>> = lowpasses.iter().map(|&lowpass| log_of(NoiseShape { corner: 0.0, lowpass, white: 1.0 })).collect();
        let (mut best, mut at) = (f64::INFINITY, (0, 0, 0.0));
        for (a, ra) in rise.iter().enumerate() {
            for (b, fb) in fall.iter().enumerate() {
                let (mut s, mut s2) = (0.0, 0.0);
                for (k, &(_, lv)) in pts.iter().enumerate() {
                    let r = lv - ra[k] - fb[k];
                    s += r;
                    s2 += r * r;
                }
                let e = s2 - s * s / n;
                if e < best - 1e-12 {
                    (best, at) = (e, (a, b, s / n));
                }
            }
        }
        NoiseShape { corner: corners[at.0], lowpass: lowpasses[at.1], white: at.2.exp() }
    }
}

/// The white density and the shape of a regulator's noise: the graph's shape, at the height that keeps the table's rms
/// over its band (or the table's density as the white level); flat without a graph.
pub fn noise_shape(p: &RegulatorSpec) -> Option<(f64, Option<NoiseShape>)> {
    let n = p.noise.as_ref()?;
    let Some(c) = &p.noise_curve else { return Some((n.density(), None)) };
    let s = c.fit();
    let d = match *n {
        Noise::Rms { rms, f_low, f_high } => rms / s.band(f_low, f_high),
        Noise::Density { density } => density,
    };
    Some((d, Some(s)))
}

/// An LDO that holds its SENSE/ADJ pin at `vout` (ADI's ADP71xx): wired to OUT it is a fixed regulator, through a divider it
/// sets a higher output (the adjustable versions are the same with `vout` 1.2 V). Pins in the order `in gnd out sense en`,
/// then `ss` and `pg` when the part has them.
#[derive(Clone, Debug, Deserialize)]
pub struct SensePins {
    /// The feedback is inside, taken from OUT: the part has an EN pin but no SENSE pin (AP2112). Pins: `in gnd out en`.
    #[serde(default)]
    pub internal: bool,
    /// The SENSE/ADJ pin's input current at `vout` (A): a resistor to ground.
    #[serde(default)]
    pub sense_bias: f64,
    /// The input's rising undervoltage lockout (V).
    pub uvlo: f64,
    /// The EN pin's rising threshold (V).
    pub en_threshold: f64,
    /// A current out of EN while the part is on (A; ADP7102's programmable UVLO hysteresis), 0: none.
    #[serde(default)]
    pub en_hysteresis: f64,
    /// A current into EN (A; a pull-down), 0: none.
    #[serde(default)]
    pub en_pull_down: f64,
    /// Ground current growth with the output current (A per A) and in shutdown (A).
    #[serde(default)]
    pub iq_per_a: f64,
    #[serde(default)]
    pub iq_off: f64,
    /// Start-up time: from EN to 90 % of the output, with the SS pin open (s).
    pub t_start: f64,
    /// The SS pin: the current it sources (A) and the voltage at 90 % of the output (V): an external CSS adds
    /// `v90` × CSS / `current` to the start-up time. None: the soft start is inside.
    #[serde(default)]
    pub ss: Option<SoftStartPin>,
    /// The PG pin (open drain): low while SENSE is below `threshold` × `vout` or the part is off; `r_on` its on resistance.
    #[serde(default)]
    pub pg: Option<PgPin>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SoftStartPin {
    pub current: f64,
    pub v90: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PgPin {
    pub threshold: f64,
    pub r_on: f64,
}

/// The soft start's current, its voltage at 90 % and the capacitor inside that gives the start-up time with nothing on SS.
fn soft_start(s: &SensePins) -> (f64, f64, f64) {
    let (i, v90) = s.ss.as_ref().map_or((1e-6, 1.0), |p| (p.current, p.v90));
    (i, v90, s.t_start * i / v90)
}

/// Python's `repr` of a float: the shortest that reads back, with ".0" on whole numbers ("5.0", "1.25").
fn repr(x: f64) -> String {
    format!("{x:?}")
}

/// The ripple path's shape (Q16): k_lo at low frequencies, plus high-passes of the input, each (gain, corner Hz). Two of them make a
/// curve that falls gently and then steeply (the LM317's).
#[derive(Clone, Debug, PartialEq)]
pub struct RippleShape {
    pub k_lo: f64,
    pub terms: Vec<(f64, f64)>,
}

impl RippleShape {
    /// The ripple rejection (dB) at `f` Hz: -20 log |k_lo + sum a jx / (1 + jx)|, x = f / corner.
    pub fn rejection(&self, f: f64) -> f64 {
        let (mut re, mut im) = (self.k_lo, 0.0);
        for &(a, fc) in &self.terms {
            let x = f / fc;
            let d = 1.0 + x * x;
            re += a * x * x / d;
            im += a * x / d;
        }
        -20.0 * (re * re + im * im).sqrt().log10()
    }
}

/// The shape fitted to the graph's points and the table's `rr` at `rr_f` (that one weighted ten times, so that the model keeps the
/// table's value), least squares in dB, from several starts (Q16). None without a graph.
pub fn rr_shape(p: &RegulatorSpec) -> Option<RippleShape> {
    if p.rr_curve.len() < 2 {
        return None;
    }
    let mut pts: Vec<(f64, f64, f64)> = p.rr_curve.iter().map(|q| (q[0], q[1], 1.0)).collect();
    pts.push((p.rr_f, p.rr, 10.0));
    let (f0, f1) = (pts.iter().map(|q| q.0).fold(f64::MAX, f64::min), pts.iter().map(|q| q.0).fold(f64::MIN, f64::max));
    let shape = |x: &[f64]| RippleShape { k_lo: 10f64.powf(x[0]), terms: x[1..].chunks(2).map(|c| (10f64.powf(c[0]), 10f64.powf(c[1]))).collect() };
    let mut cost = |x: &[f64]| -> f64 {
        let s = shape(x);
        // the gains no more than the input itself (0 dB), the corners near the graph (else a gain and its corner run away together)
        if s.k_lo + s.terms.iter().map(|t| t.0).sum::<f64>() > 1.0 || s.terms.iter().any(|t| t.1 < f0 / 10.0 || t.1 > f1 * 100.0) {
            return 1e9;
        }
        pts.iter().map(|&(f, db, w)| w * (s.rejection(f) - db).powi(2)).sum()
    };
    let k0 = -p.rr / 20.0;
    let (l0, l1) = (f0.log10(), f1.log10());
    let mut best: Option<(Vec<f64>, f64)> = None;
    // starts: the first corner low or in the middle, the second high; gains a decade above the table's
    for a in [0.25, 0.5] {
        for b in [0.75, 1.0, 1.5] {
            let x0 = [k0, k0 + 1.0, l0 + a * (l1 - l0), -0.5, l0 + b * (l1 - l0)];
            let (x, c) = super::num::nelder_mead(&mut cost, &x0, 6000, 12000, 1e-10, 1e-12);
            if best.as_ref().is_none_or(|b| c < b.1) {
                best = Some((x, c));
            }
        }
    }
    best.map(|(x, _)| {
        let mut s = shape(&x);
        // a high-pass the graph did not need ends with a gain that is nothing (ADP7102's second: 1.8e-12 of the input, 1e-8 of what
        // comes through at low frequencies) and whose digits differ between systems (1.77e-12 on Windows, 3.50e-12 on Linux): left
        // out, the model is the same everywhere. (ADP7118's first, 4e-4 of the low-frequency gain, stays.)
        let floor = 1e-5 * s.k_lo;
        s.terms.retain(|t| t.0 > floor);
        // two that ended at one corner are one: how its gain is shared between them means nothing and differs between systems as well
        // (LP2950: 0.0079 and 0.9916 on Windows, 0.0016 and 0.9979 on Linux)
        if let [a, b] = s.terms[..]
            && (a.1 / b.1 - 1.0).abs() < 1e-3
        {
            s.terms = vec![(a.0 + b.0, if a.0 > b.0 { a.1 } else { b.1 })];
        }
        s
    })
}

/// The `.subckt` (pins: in gnd out, or in adj out).
pub fn regulator_model(p: &RegulatorSpec) -> String {
    let n = &p.common.name;
    let adj = p.adjustable;
    let r = if adj { "adj" } else { "gnd" };
    let head = match (&p.sense, adj) {
        (Some(s), _) => format!(".subckt {n} in gnd out{} en{}{}", if s.internal { "" } else { " sense" }, if s.ss.is_some() { " ss" } else { "" }, if s.pg.is_some() { " pg" } else { "" }),
        (None, true) => format!(".subckt {n} in adj out"),
        (None, false) => format!(".subckt {n} in gnd out"),
    };
    let vin0 = p.vin0.unwrap_or(6.25);
    // the ripple path: flat (k_rr), or k_rr and high-passes of the input fitted to the graph (Q16)
    let mut shape = rr_shape(p);
    let mut k_rr = shape.as_ref().map_or(10f64.powf(-p.rr / 20.0), |s| s.k_lo);
    if adj {
        // the ripple rejection is given at the output set to rr_vout: on the reference it is that much smaller
        let k = p.vout / p.rr_vout.unwrap_or(p.vout);
        k_rr *= k;
        if let Some(s) = shape.as_mut() {
            for t in &mut s.terms {
                t.0 *= k;
            }
        }
    }
    // at DC the input reaches the output by the line regulation; above ~1 Hz only by the ripple rejection
    let k_dc = p.line - k_rr;
    let (density, nshape) = noise_shape(p).unwrap_or((0.0, None));
    let ro = p.rout;
    let [LimitAt { diff: d1, amps: i1 }, LimitAt { diff: d2, amps: i2 }] = p.ilim;
    let slope = if d2 != d1 { (i2 - i1) / (d2 - d1) } else { 0.0 };
    let mut l: Vec<String> = vec![
        head,
        "* line regulation through a slow path (the data sheet's DC figure) and the ripple from the input (flat, the ripple rejection)".into(),
        format!("Elf lfa {r} in {r} 1"),
        "Rlf lfa lf 1.59Meg".into(),
        format!("Clf lf {r} 100n"),
    ];
    if let Some(sh) = &shape {
        // the ripple rising with frequency: high-passes of the input (their corners fitted to the data sheet's graph, Q16)
        // (from a copy of the input: a capacitor from the pin would push its current into ADJ, which an LM317's R2 turns into output)
        l.push("* the ripple rising with frequency: high-passes of a copy of the input, fitted to the data sheet's ripple rejection graph".into());
        l.push(format!("Erh rhi 0 in {r} 1"));
        for (k, &(_, fc)) in sh.terms.iter().enumerate() {
            l.push(format!("Crh{k} rhi rh{k} {}", g(1.0 / (2.0 * std::f64::consts::PI * fc * 1e3), 6)));
            l.push(format!("Rrh{k} rh{k} 0 1k"));
        }
    }
    l.extend([
        "* output noise (taken as flat over the data sheet's band): a 1 k resistor's noise, scaled".into(),
        format!("Rnz nz {r} 1k"),
    ]);
    let mut nz = "nz";
    if let Some(s) = &nshape {
        l.push("* its shape, fitted to the data sheet's noise density graph: rising as 1/f below a corner, falling above the loop's bandwidth".into());
        if s.corner > 0.0 {
            l.push(format!("* flicker Rnz {}", g(s.corner, 4)));
        }
        if let Some((f0, q)) = s.lowpass {
            // a series R-L-C driven by a copy of the noise; the resistor a controlled source, so that it adds no noise
            let c = 1e-9;
            let ind = 1.0 / ((2.0 * std::f64::consts::PI * f0).powi(2) * c);
            l.extend([
                format!("Enf nf1 {r} nz {r} 1"),
                format!("Bnf nf1 nf2 I=V(nf1,nf2)/{}", g((ind / c).sqrt() / q, 6)),
                format!("Lnf nf2 nf3 {}", g(ind, 6)),
                format!("Cnf nf3 {r} {}", g(c, 6)),
            ]);
            nz = "nf3";
        }
    }
    if let Some([lo, hi]) = p.vrange {
        // the data sheet's min and max of the output (part to part), for the variation analyses; 0 V otherwise
        l.extend([
            "* the output's difference from part to part (0 V; the variation analyses move it between the data sheet's min and max)".into(),
            format!("Vtol vt {r} DC 0"),
            format!("* spread Vtol {} {} {} (data sheet: {} to {} V)", g(lo - p.vout, 6), g(hi - p.vout, 6), if adj { "vref" } else { "vout" }, g(lo, 6), g(hi, 6)),
        ]);
    }
    l.extend([
        format!(
            "Btgt t0 {r} V={}+{}*(V(lf,{r})-{})+{}*(V(in,{r})-{}){}",
            g(p.vout + ro * p.iout0.unwrap_or(0.0), 6),
            g(k_dc, 6),
            g(vin0, 6),
            g(k_rr, 6),
            g(vin0, 6),
            if p.vrange.is_some() { format!("+V(vt,{r})") } else { String::new() }
        ) + &p.temp.as_ref().map(|c| format!("+{}*{}", g(p.vout, 6), c.expr())).unwrap_or_default()
            + &shape.as_ref().map(|sh| sh.terms.iter().enumerate().map(|(k, t)| format!("+{}*V(rh{k})", g(t.0, 6))).collect::<String>()).unwrap_or_default(),
        format!("En tgt t0 {nz} {r} {}", g(density / (K4T * 1e3).sqrt(), 6)),
    ]);
    // the ceiling the input leaves: in − dropout (the dropout grows with the output current; the output resistance already
    // drops ro × I, the dropout's own part is the rest)
    let rdo = (p.rdo - ro).max(0.0);
    // a part with a real dropout resistance (AP2112, 0.42 ohm) has it in the current limit below instead: the most current the input
    // leaves, (in − vdo0 − out) / rdo. A term in I(Vs) here closes a loop that has no operating point with the output shorted. The
    // parts made before keep their text
    let by_current = p.sense.as_ref().is_some_and(|s| s.internal) && rdo > 0.0;
    let ceiling = if by_current { format!("Bdo ind {r} V=V(in,{r})-{}", g(p.vdo0, 6)) } else { format!("Bdo ind {r} V=V(in,{r})-{}-{}*I(Vs)", g(p.vdo0, 6), g(rdo, 6)) };
    l.extend(["* the ceiling the input leaves (the dropout)".into(), ceiling]);
    // out = min(x, ceiling), softly, the way the earlier bundled models clamped (a high gain into a diode): it converges
    // where smooth formulas did not (the bundled mixed-signal sample's 555)
    let clamp = |name: &str, x: &str, ceiling: &str, out: &str| -> Vec<String> {
        vec![
            format!("Ex{name} xh{name} {r} {x} {ceiling} 1000"),
            format!("D{name} xh{name} yh{name} DREG"),
            format!("Ry{name} yh{name} {r} 1k"),
            format!("Ey{name} y{name} {r} yh{name} {r} 0.001"),
            format!("Ec{name} {out} {r} {x} y{name} 1"),
        ]
    };
    let x = match &p.sense {
        Some(s) => {
            sense_lines(p, s, &mut l);
            "fb"
        }
        None => "tgt",
    };
    l.push("* the target, no higher than the dropout's ceiling".into());
    l.extend(clamp("1", x, "ind", "c1"));
    // the current limit: the output no higher than the output voltage plus ro times the limit (smaller at a large input −
    // output difference). Compared as currents (amps as volts): the clamp's own offset (its diode's drop / 1000, 0.65 mV)
    // would be 0.5 A through an output resistance of a milliohm, but is 0.65 mA as a current
    let ilim = format!("limit({}+{}*(V(in,{r})-V(out,{r})-{}),{},{})", g(i1, 6), g(slope, 6), g(d1, 6), g(i1.min(i2), 6), g(i1.max(i2), 6));
    let ilim = if by_current { format!("min({ilim},(V(in,{r})-{}-V(out,{r}))/{})", g(p.vdo0, 6), g(p.rdo, 6)) } else { ilim };
    l.extend([
        "* the current limit: the current the target asks for (amps as volts), no more than the limit".into(),
        format!("Bu u {r} V=(V(c1,{r})-V(out,{r}))/{}", g(ro, 6)),
        format!("Blim cl {r} V={ilim}"),
    ]);
    l.extend(clamp("2", "u", "cl", "uc"));
    l.extend([
        format!("Bc2 c2 {r} V=V(out,{r})+{}*V(uc,{r})", g(ro, 6)),
        "* output through the load regulation's resistance, one way only: the pass element sources the output's current from the".into(),
        format!("* input but cannot sink it (a current pushed into the output raises it, through {} kohm to the reference: the", g(SINK_OHMS / 1e3, 6)),
        "* feedback's and the pass element's leakage); the diode below carries a dead or reversed input".into(),
        format!("Eo o {r} c2 {r} 1"),
        "Vs o os DC 0".into(),
        format!("Bro os out I=max(V(os,out),0)/{}", g(ro, 6)),
        format!("Rsink out {r} {}", g(SINK_OHMS, 6)),
        "* the pass element's parasitic diode from the output back to the input: a dead or reversed input pulls the output down".into(),
        "Dback out in DREG".into(),
        // the input supplies what the pass element sends out, less the sink resistor's own current (the data sheet's ground
        // current already holds the feedback's)
        format!("Bin in {r} I=max(I(Vs)-max(V(out,{r}),0)/{},0)", g(SINK_OHMS, 6)),
    ]);
    if adj {
        l.extend([
            "* adjustment pin current (out of ADJ)".into(),
            format!("Iadj in adj DC {}", g(p.iadj, 6)),
            format!(
                "* spread Iadj {} {} iadj (data sheet: typ {} uA, max {} uA; no min, so from typ)",
                g(p.iadj, 6),
                g(p.iadj_max, 6),
                g(p.iadj * 1e6, 6),
                g(p.iadj_max * 1e6, 6)
            ),
        ]);
    } else if let Some(s) = &p.sense {
        l.extend([
            "* ground current: on (growing with the output current) or in shutdown, flat above a few volts".into(),
            format!("Bq in gnd I=({}*V(on,gnd)+{}*(1-V(on,gnd)))*tanh(V(in,gnd)/2)+{}*I(Vs)", g(p.iq, 6), g(s.iq_off, 6), g(s.iq_per_a, 6)),
        ]);
        if let Some(pg) = &s.pg {
            l.extend([
                format!("* PG (open drain): pulled low while SENSE is below {} % of its target or the part is off", g(pg.threshold * 100.0, 6)),
                format!("Bpg pg gnd I=V(pg,gnd)/{}*(1-V(on,gnd)*step(V({},gnd)-{},0.01))", g(pg.r_on, 6), if s.internal { "out" } else { "sense" }, g(pg.threshold * p.vout, 6)),
                "Rpg pg gnd 100Meg".into(),
            ]);
        }
    } else {
        // flat above a few volts of input, like a resistor near 0 V: a constant current would pull on an unpowered input,
        // and a sharp switch-on (step) left the bundled mixed-signal sample without a DC solution at −40 °C
        l.extend(["* ground (quiescent) current: flat above a few volts, like a resistor near 0 V".into(), format!("Bq in gnd I={}*tanh(V(in,gnd)/2)", g(p.iq, 6))]);
    }
    l.extend([".model DREG D(IS=1e-12 N=1)".into(), format!(".ends {n}")]);
    l.join("\n")
}

/// The lines of an LDO that holds its SENSE pin (`SensePins`): on (UVLO and EN), the soft start, and `fb`, the target with
/// the soft start's ramp moved by what SENSE is short of it (the output the clamps then follow).
fn sense_lines(p: &RegulatorSpec, s: &SensePins, l: &mut Vec<String>) {
    let (iss, v90, cint) = soft_start(s);
    let vfull = v90 / 0.9;
    let ss = if s.ss.is_some() { "ss" } else { "ssi" };
    l.extend([
        "* on: the input above its undervoltage lockout and EN above its threshold".into(),
        format!("Bon on gnd V=step(V(in,gnd)-{},0.05)*step(V(en,gnd)-{},0.01)", g(s.uvlo, 6), g(s.en_threshold, 6)),
        "Ren en gnd 100Meg".into(),
    ]);
    if s.en_pull_down > 0.0 {
        l.push(format!("Ben en gnd I={}*tanh(V(en,gnd)/0.1)", g(s.en_pull_down, 6)));
    }
    if s.en_hysteresis > 0.0 {
        l.extend(["* the EN/UVLO hysteresis: a current out of EN while on (raises EN through the user's divider)".into(), format!("Bhy gnd en I={}*V(on,gnd)", g(s.en_hysteresis, 6))]);
    }
    l.extend([
        format!(
            "* soft start: {} uA into {}{} (90 % of the output at {} V); discharged while off",
            g(iss * 1e6, 6),
            g(cint * 1e12, 6),
            if s.ss.is_some() { " pF and the SS pin's CSS" } else { " pF" },
            g(v90, 6)
        ),
        // (above its top the ramp pulls SS back down. Held at 0 there, the iteration had no slope to follow: from 0 V the full current
        // into Rssl said SS = 1150 V, from there no current said 0 V, and so on for ever)
        format!("Bss gnd {ss} I=V(on,gnd)*{}*min(({}-V({ss},gnd))/0.05,1)", g(iss, 6), g(vfull * 1.5, 6)),
        format!("Css {ss} gnd {}", g(cint, 6)),
        format!("Rssl {ss} gnd 1G"),
        format!("Bsd {ss} gnd I=(1-V(on,gnd))*V({ss},gnd)/1k"),
    ]);
    if s.internal {
        l.extend(["* the target with the soft start's ramp".into(), format!("Bfb fb gnd V=V(tgt,gnd)*limit(V({ss},gnd)/{},0,1)", g(vfull, 6))]);
        return;
    }
    l.extend([
        "* SENSE/ADJ held at the target: wired to OUT a fixed output, through a divider a higher one".into(),
        format!("Rsen sense gnd {}", g(p.vout / s.sense_bias, 6)),
        format!("Bfb fb gnd V=V(tgt,gnd)*limit(V({ss},gnd)/{},0,1)+V(out,gnd)-V(sense,gnd)", g(vfull, 6)),
    ]);
}

/// The resistance a regulator's output sinks through when a current is pushed into it (its pass element is off): the
/// feedback divider and leakage. Large enough to look open next to any load, small enough that an unloaded output is not left
/// floating.
const SINK_OHMS: f64 = 100e3;

/// What the model is made from and what it leaves out (`sim.limits`).
pub fn regulator_limits(p: &RegulatorSpec) -> Vec<String> {
    let adj = p.adjustable;
    // a limit that falls as the difference grows (a foldback, or a protection of the pass transistor): say the two points
    let (lo, hi) = (&p.ilim[0], &p.ilim[1]);
    let amps = |a: f64| if a < 1.0 { format!("{} mA", g(a * 1e3, 3)) } else { format!("{} A", g(a, 3)) };
    let fold = if (hi.diff - lo.diff) * (hi.amps - lo.amps) < 0.0 {
        let (near, far) = if lo.diff < hi.diff { (lo, hi) } else { (hi, lo) };
        format!("入出力の差が大きいほど減る: 差 {} V で {}、{} V 以上で {}", g(near.diff, 3), amps(near.amps), g(far.diff, 3), amps(far.amps))
    } else {
        "入出力の差で変わる".into()
    };
    let noise = match (&p.noise, noise_shape(p)) {
        (Some(_), Some((d, Some(s)))) => format!(
            "出力雑音 {} nV/√Hz (データシートの雑音の密度の図の形に合わせた: {}{}。高さは表の rms に合わせた)",
            g(d * 1e9, 3),
            if s.corner > 0.0 { format!("{:.0} Hz より下で 1/f に上がり", s.corner) } else { "低い周波数で平ら".into() },
            match s.lowpass {
                Some((f0, q)) => format!("、{:.0} kHz の辺りから下がる (2 次、Q {})", f0 / 1e3, g(q, 2)),
                None => String::new(),
            }
        ),
        (Some(n), _) => format!("出力雑音 {} nV/√Hz (平ら)", g(n.density() * 1e9, 6)),
        (None, _) => "出力雑音は入れていない (データシートに値が無い)".into(),
    };
    let out = if adj { format!("基準 {} V (OUT − ADJ)、ADJ の電流 {} µA", repr(p.vout), g(p.iadj * 1e6, 6)) } else { format!("出力 {} V{}", repr(p.vout), p.iout0.map(|i| format!(" (負荷 {} mA で)", g(i * 1e3, 6))).unwrap_or_default()) };
    let at10 = match (adj, p.rr_vout) {
        (true, Some(v)) => format!("、出力 {} V の設定で", g(v, 6)),
        _ => String::new(),
    };
    let mut rows = vec![
        format!("データシートの typ の値から作った等価モデルです (メーカーのモデルではありません)。出典: {}。データシートとの比べは docs/models/regulators.md。", p.cite),
        format!(
            "再現しているもの: {out}、ライン・レギュレーション、ロード・レギュレーション、ドロップアウト、{}電流制限 ({fold})、リップル除去 {} dB ({} Hz{at10}。{})、{noise}。",
            if adj { String::new() } else { format!("グラウンド電流 {} mA (入力が数 V 以上で)、", g(p.iq * 1e3, 6)) },
            g(p.rr, 6),
            g(p.rr_f, 6),
            match rr_shape(p) {
                // the model's rejection at the decades of the graph
                Some(sh) => format!(
                    "{}: {}",
                    // a graph's point above 1 kHz: the list that follows starts below it, where the rejection is higher
                    if p.rr_f > 1e3 { "周波数による違いはデータシートのグラフに合わせた" } else { "高い周波数では、データシートのグラフに合わせて下がる" },
                    [1e3, 1e4, 1e5].iter().filter(|f| **f <= p.rr_curve.iter().map(|q| q[0]).fold(0.0, f64::max) * 1.5).map(|&f| format!("{} kHz で {:.0} dB", g(f / 1e3, 3), sh.rejection(f))).collect::<Vec<_>>().join("、")
                ),
                None => "どの周波数でも同じとした".to_string(),
            },
        ),
    ];
    if let Some(s) = &p.sense {
        let (iss, v90, _) = soft_start(s);
        let mut pins = vec![
            format!(
                "SENSE/ADJ ピンを {} V に保ちます: OUT につなぐと出力 {} V、OUT と GND の間の分圧 (R1・R2) を通すと出力 = {} V × (1 + R1/R2)。SENSE をつながないと出力は上がりきるので、必ず OUT か分圧につないでください (SENSE に流れ込む電流 {} µA)",
                repr(p.vout),
                repr(p.vout),
                repr(p.vout),
                g(s.sense_bias * 1e6, 6)
            ),
            format!(
                "入力が {} V (UVLO) を超え、EN が {} V を超えると動きます{}{} (しきい値のヒステリシスは入れていない。EN は使わなければ VIN へ)",
                g(s.uvlo, 6),
                g(s.en_threshold, 6),
                if s.en_hysteresis > 0.0 { format!("。動いている間は EN から {} µA が出て、分圧で決めた入力の電圧にヒステリシスを付けます", g(s.en_hysteresis * 1e6, 6)) } else { String::new() },
                if s.en_pull_down > 0.0 { format!("。EN は {} µA で引き下げ", g(s.en_pull_down * 1e6, 6)) } else { String::new() }
            ),
            format!(
                "起動: EN から出力の 90 % まで {} µs{}",
                g(s.t_start * 1e6, 6),
                if s.ss.is_some() { format!(" (SS ピンを開放のとき)。SS ピンと GND の間の CSS で {} V × CSS ÷ {} µA だけ長くなります (SS を GND につながないこと)", g(v90, 6), g(iss * 1e6, 6)) } else { String::new() }
            ),
            format!("グラウンド電流は出力電流 1 A あたり {} mA 増え、停止中は {} µA", g(s.iq_per_a * 1e3, 6), g(s.iq_off * 1e6, 6)),
        ];
        if s.internal {
            pins.remove(0);
        }
        if let Some(pg) = &s.pg {
            pins.push(format!("PG (オープンドレイン、オン抵抗 {} Ω) は、SENSE が目標の {} % を下回るか止まっている間 Low (上がりと下がりのしきい値の違いは入れていない)。プルアップ抵抗が要ります", g(pg.r_on, 6), g(pg.threshold * 100.0, 6)));
        }
        rows.push(format!("{}。", pins.join("。")));
    }
    if !p.from_figures.is_empty() {
        rows.push(format!("データシートの表に無い値: {}。", p.from_figures));
    }
    if let Some([lo, hi]) = p.vrange {
        rows.push(if adj {
            format!(
                "部品ごとの違い (基準電圧 {}〜{} V はデータシートの min と max、ADJ の電流 {}〜{} µA は typ〜max。min は無い) は、ばらつき・最悪ケースの解析でだけ入ります (ふだんの解析は typ)。",
                g(lo, 6),
                g(hi, 6),
                g(p.iadj * 1e6, 6),
                g(p.iadj_max * 1e6, 6)
            )
        } else {
            format!("出力電圧の部品ごとの違い ({}〜{} V、データシートの min と max) は、ばらつき・最悪ケースの解析でだけ入ります (ふだんの解析は typ)。", g(lo, 6), g(hi, 6))
        });
    }
    if let Some(c) = &p.temp {
        rows.push(format!(
            "温度による{}の変化 ({}): {}。温度を設定した解析・温度スイープ・自己発熱で効きます (27 ℃ でデータシートの 25 ℃ の値)。",
            if adj { "基準電圧" } else { "出力電圧" },
            c.from,
            c.span()
        ));
    }
    rows.push(format!(
        "出力は電流を出すだけで吸い込みません (実物と同じ)。外から電流を押し込まれると、出力は {} kΩ (帰還の抵抗と漏れの代わり) を通して上がります。出力から入力へは、出力の素子の寄生ダイオードがあり、入力が出力より下がる (電源を切る・逆につなぐ) と出力の電流が入力へ流れます。",
        g(SINK_OHMS / 1e3, 6)
    ));
    rows.push(format!(
        "扱わないもの: {}{}熱による停止、負荷や入力が急に変わったときの応答、出力の容量による安定性{}。",
        if p.vrange.is_some() { "" } else { "出力電圧の誤差 (出力はちょうど公称値)、" },
        if p.temp.is_some() { "出力電圧以外の温度による変化、" } else { "温度による変化と" },
        match (adj, p.min_load) {
            (true, Some(i)) => format!("、最小負荷電流 ({} mA)", g(i * 1e3, 6)),
            _ => String::new(),
        }
    ));
    rows.push("最終の確認は、メーカーの公式モデルで行ってください。".into());
    rows
}

pub(super) fn fit_regulator(p: &RegulatorSpec) -> Result<Out, String> {
    check_regulator(p)?;
    if p.negative {
        let mut limits = regulator_limits(p);
        limits.insert(1, "負の電圧のレギュレータです。正のレギュレータのモデルを、GND (ADJ) を中心に電圧と電流を全部裏返して使っています (入力・出力の電圧と、IN から出ていく電流、GND (ADJ) に入る電流が負の向き)。".into());
        return Ok((negative_model(p), limits, vec![], vec![]));
    }
    Ok((regulator_model(p), regulator_limits(p), vec![], vec![]))
}

/// A negative regulator: the positive model (`{name}_P`) between mirrored nodes. Every voltage is turned over around the reference
/// pin (GND, or ADJ) and every current with it: the input is fed -V(in) and the current it draws leaves the IN pin; the output pin
/// is -V(out of the model) and its load current is drawn from the model's output.
pub fn negative_model(p: &RegulatorSpec) -> String {
    let n = p.common.name.clone();
    let inner = RegulatorSpec { common: super::Common { name: format!("{n}_P"), ..p.common.clone() }, ..p.clone() };
    let r = if p.adjustable { "adj" } else { "gnd" };
    // the variation analyses look for a spread's element under the instance: the inner model's are under X1
    let mut l: Vec<String> = regulator_model(&inner).lines().map(|l| l.strip_prefix("* spread ").map_or_else(|| l.to_string(), |s| {
        // a nested instance's elements are named with the instance as a suffix (Vtol.X1)
        let (el, rest) = s.split_once(' ').unwrap_or((s, ""));
        format!("* spread {el}.X1 {rest}")
    })).collect();
    l.push(format!(".subckt {n} in {r} out"));
    l.push(format!("* a negative regulator: the positive {n}_P with every voltage and current turned over around {r}"));
    l.extend([
        format!("Bmi xi {r} V=-V(in,{r})"),
        "Vsi xi mi DC 0".into(),
        format!("Bin {r} in I=I(Vsi)"),
        format!("Bmo xo {r} V=-V(mo,{r})"),
        "Vso out xo DC 0".into(),
        format!("Bml mo {r} I=I(Vso)"),
        format!("X1 mi {r} mo {n}_P"),
    ]);
    l.push(format!(".ends {n}"));
    l.join("
")
}

/// The part's `sim.params` the model sets (only those the part already has are written): the output (or the
/// reference) and the dropout at 1 A.
pub(super) fn regulator_params(p: &RegulatorSpec) -> Vec<(String, f64)> {
    vec![("vout".into(), p.vout), ("vref".into(), p.vout), ("dropout".into(), p.vdo0 + p.rdo * 1.0)]
}

/// Values the template cannot use, with what to fix.
pub fn check_regulator(p: &RegulatorSpec) -> Result<(), String> {
    for (what, v) in [("出力電圧", p.vout), ("出力抵抗 (ロード・レギュレーション)", p.rout), ("リップル除去の周波数", p.rr_f)] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!("{what}は 0 より大きい数にしてください"));
        }
    }
    if let Some(c) = &p.temp {
        c.check()?;
    }
    if let Some(s) = &p.sense {
        if p.adjustable || p.negative {
            return Err("SENSE ピンの形 (sense) は、正の固定のレギュレータとして書いてください (adjustable・negative と一緒には使えません)".into());
        }
        if !((s.internal || s.sense_bias > 0.0) && s.t_start > 0.0 && s.en_threshold > 0.0) {
            return Err("SENSE の電流・起動時間・EN のしきい値は 0 より大きい数にしてください".into());
        }
        if s.ss.as_ref().is_some_and(|ss| !(ss.current > 0.0 && ss.v90 > 0.0)) || s.pg.as_ref().is_some_and(|pg| !(pg.r_on > 0.0 && pg.threshold > 0.0 && pg.threshold < 1.0)) {
            return Err("SS の電流と電圧は 0 より大きく、PG のしきい値は 0〜1 の割合、オン抵抗は 0 より大きくしてください".into());
        }
    }
    if p.ilim.iter().any(|l| !(l.amps > 0.0)) {
        return Err("電流制限は 0 より大きい電流にしてください (データシートの「ピーク電流」「短絡電流」)".into());
    }
    if let Some([lo, hi]) = p.vrange
        && !(lo <= p.vout && p.vout <= hi)
    {
        return Err("出力電圧の min・max の間に typ が入っていません。データシートの値を確かめてください".into());
    }
    if p.vdo0 < 0.0 || p.rdo < 0.0 || p.iq < 0.0 || p.rr <= 0.0 {
        return Err("ドロップアウト・グラウンド電流は 0 以上、リップル除去は dB の正の数にしてください".into());
    }
    if let Some(c) = &p.noise_curve
        && (c.points.len() < 4 || c.points.iter().any(|q| q[0] <= 0.0 || q[1] <= 0.0) || p.noise.is_none())
    {
        return Err("雑音の密度の図の点は、正の周波数と密度で 4 つ以上にし、表の雑音 (noise) も入れてください".into());
    }
    if let Some(Noise::Rms { f_low, f_high, .. }) = p.noise
        && f_high <= f_low
    {
        return Err("雑音の帯域は、上の周波数を下の周波数より大きくしてください".into());
    }
    Ok(())
}

/// A shunt reference's typ values (TL431).
#[derive(Clone, Debug, Deserialize)]
pub struct ShuntSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub cite: String,
    /// Reference voltage at 10 mA (V), with its min and max.
    pub vref: f64,
    pub vref_min: f64,
    pub vref_max: f64,
    /// REF input current (A), and its max (M2: the variation analyses move Rref between typ and max; none: no spread).
    pub iref: f64,
    #[serde(default)]
    pub iref_max: Option<f64>,
    /// ΔVref / ΔVKA (V/V, negative).
    pub dvref_dvka: f64,
    /// Dynamic impedance (Ω).
    pub zka: f64,
    /// Off-state cathode current (A) at `ioff_v` (V).
    pub ioff: f64,
    pub ioff_v: f64,
    /// Minimum cathode current for regulation (A; said in the notes).
    pub imin: f64,
    /// The reference against the temperature (M8); none: the same at every temperature.
    #[serde(default)]
    pub temp: Option<super::TempCurve>,
}

/// The `.subckt` (pins: cat ref an).
pub fn shunt_model(p: &ShuntSpec) -> String {
    let n = &p.common.name;
    let gk = 1.0 / p.zka;
    let w = 0.3e-3;
    // the knee: below it the cathode carries almost nothing; above it gk A/V. At IKA = 10 mA, REF is the data sheet's Vref
    let th = p.vref - 10e-3 / gk;
    let tc = p.temp.as_ref().map(|c| format!("-{}*{}", g(p.vref, 6), c.expr())).unwrap_or_default();
    let x = format!("((V(ref,an)-V(vt,an)-{}-{}*(V(cat,an)-{}){tc})/{})", g(th, 6), g(p.dvref_dvka, 6), g(p.vref, 6), g(w, 6));
    [
        format!(".subckt {n} cat ref an"),
        format!("* reference input current (typ, at {} V)", g(p.vref, 6)),
        format!("Rref ref an {}", g(p.vref / p.iref, 6)),
        match p.iref_max.filter(|m| *m > p.iref) {
            Some(m) => format!("* spread Rref {} {} iref (data sheet: typ {} uA, max {} uA; no min, so from typ)", g(p.vref / m, 6), g(p.vref / p.iref, 6), g(p.iref * 1e6, 6), g(m * 1e6, 6)),
            None => String::new(),
        },
        "* the cathode current rises with REF above the knee (slope 1 / dynamic impedance; a smooth knee 0.3 mV wide); REF moves with".into(),
        "* the cathode voltage by the data sheet's ratio; the cathode needs about 1.2 V".into(),
        format!("Bk cat an I={}*(0.5*({x}+abs({x}))+ln(1+exp(-abs({x}))))*step(V(cat,an)-1.2,0.2)", g(gk * w, 6)),
        format!("* off-state cathode current (typ, at {} V)", g(p.ioff_v, 6)),
        format!("Rleak cat an {}", g(p.ioff_v / p.ioff, 6)),
        "* the reference's difference from part to part (0 V; the variation analyses move it between the data sheet's min and max)".into(),
        "Vtol vt an DC 0".into(),
        format!(
            "* spread Vtol {} {} vref (data sheet: {} to {} V)",
            g(p.vref_min - p.vref, 6),
            g(p.vref_max - p.vref, 6),
            g(p.vref_min, 6),
            g(p.vref_max, 6)
        ),
        format!(".ends {n}"),
    ]
    .into_iter()
    .filter(|l| !l.is_empty())
    .collect::<Vec<_>>()
    .join("\n")
}

pub fn shunt_limits(p: &ShuntSpec) -> Vec<String> {
    vec![
        format!("データシートの typ の値から作った等価モデルです (メーカーのモデルではありません)。出典: {}。データシートとの比べは docs/models/regulators.md。", p.cite),
        format!(
            "再現しているもの: 基準電圧 {} V (IKA = 10 mA)、REF の入力電流 {} µA、ΔVref/ΔVKA −{} mV/V、動的インピーダンス {} Ω、停止中のカソード電流 {} µA。",
            g(p.vref, 6),
            g(p.iref * 1e6, 6),
            g(-p.dvref_dvka * 1e3, 6),
            g(p.zka, 6),
            g(p.ioff * 1e6, 6)
        ),
        match p.iref_max.filter(|m| *m > p.iref) {
            Some(m) => format!("基準電圧の部品ごとの違い ({:.3}〜{:.3} V、データシートの min と max) と REF の入力電流の違い ({}〜{} µA、typ と max) は、ばらつき・最悪ケースの解析でだけ入ります (ふだんの解析は typ)。", p.vref_min, p.vref_max, g(p.iref * 1e6, 6), g(m * 1e6, 6)),
            None => format!("基準電圧の部品ごとの違い ({:.3}〜{:.3} V、データシートの min と max) は、ばらつき・最悪ケースの解析でだけ入ります (ふだんの解析は typ)。", p.vref_min, p.vref_max),
        },
        match &p.temp {
            Some(c) => format!("温度による基準電圧の変化 ({}): {}。温度を設定した解析・温度スイープ・自己発熱で効きます (27 ℃ でデータシートの 25 ℃ の値)。", c.from, c.span()),
            None => String::new(),
        },
        format!(
            "扱わないもの: {}最小カソード電流 ({} mA) より下で安定しなくなること (このモデルは小さな電流でも安定します)、周波数特性と容量負荷での発振、耐圧・最大電流を超えたときの破壊。",
            if p.temp.is_some() { "" } else { "温度による変化、" },
            g(p.imin * 1e3, 6)
        ),
        "最終の確認は、メーカーの公式モデルで行ってください。".into(),
    ]
    .into_iter()
    .filter(|r| !r.is_empty())
    .collect()
}

pub(super) fn fit_shunt(p: &ShuntSpec) -> Result<Out, String> {
    if !(p.vref > 0.0 && p.iref > 0.0 && p.zka > 0.0 && p.ioff > 0.0 && p.ioff_v > 0.0) {
        return Err("基準電圧・REF の電流・動的インピーダンス・停止中の電流は 0 より大きい数にしてください".into());
    }
    if let Some(c) = &p.temp {
        c.check()?;
    }
    if !(p.vref_min <= p.vref && p.vref <= p.vref_max) {
        return Err("基準電圧の min・max の間に typ が入っていません".into());
    }
    Ok((shunt_model(p), shunt_limits(p), vec![], vec![]))
}
