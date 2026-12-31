//! Isolated DC-DC converter modules made from a maker's selection guide (Murata MEJ2: 2 W, 5.2 kVDC, unregulated): one row
//! per part number (input and output voltage, rated current, input current at rated load, load regulation, ripple,
//! efficiency, start-up time) and what holds for the whole series (input ranges, the output's tolerance envelopes, the
//! efficiency-against-load figures, the isolation), written once in a `*.isodcdc.json` (`crates/part-lib/isodcdc/`).
//!
//! The model is an averaged one (no switching): the output is an EMF that follows the input (the data sheet's line
//! regulation 1 %/%: an unregulated push-pull) behind a resistance set by the row's load regulation (10 % → 100 % load), the
//! voltage at full load put in the middle of the series' tolerance envelope. Below the minimum load (10 %) a second, weaker
//! source behind a large resistance lifts the output towards twice its value as the data sheet's application note says
//! (the transformer's leakage spikes peak-charging an unloaded output). Neither path sinks current. The input draws the
//! output's power plus the losses, a quadratic in the load fitted to the efficiency figure's line whose full-load value is
//! nearest the row's typ (its shape scaled to that typ). The switching ripple is a sine current at twice the switching
//! frequency into the output (in proportion to its current) across an assumed 1 uF of the module's own, sized to give the
//! row's typ across the data sheet's test circuit, and one drawn from the input at the series' reflected ripple. The
//! barrier is the data sheet's 4 pF and 1 GΩ. Details:
//! `docs/code-notes/part-lib/tables.md`.

use crate::PartDef;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize)]
pub struct Input {
    /// The part number's input code ("05").
    pub code: String,
    pub nominal: f64,
    pub min: f64,
    pub max: f64,
    pub abs_max: f64,
    pub reflected_ripple_ma: f64,
    pub fuse: String,
}

/// The output's tolerance envelope against the load (%, at 10 % and 100 % load).
#[derive(Clone, Debug, Deserialize)]
pub struct Envelope {
    /// The parts it is drawn for; empty = all the others.
    pub parts: Vec<String>,
    pub from: String,
    pub hi10: f64,
    pub hi100: f64,
    pub lo10: f64,
    pub lo100: f64,
}

/// One line of an efficiency-against-load figure: efficiency (%) at the series' `efficiency_loads`, `null` where it was
/// hidden under another line.
#[derive(Clone, Debug, Deserialize)]
pub struct Curve {
    /// The figure's part numbers' start ("MEJ2S05").
    pub figure: String,
    /// The line's colour, for the notes.
    pub line: String,
    pub points: Vec<Option<f64>>,
}

/// The switching ripple: the data sheet's test circuit on the output (`c1_uf` ceramic, `c2_uf` with `esr2` ohm), the rectifier's
/// pulses at `harmonic` times the switching frequency, and the module's own output capacitance (`cint_uf`, assumed).
#[derive(Clone, Debug, Deserialize)]
pub struct Ripple {
    pub harmonic: f64,
    pub c1_uf: f64,
    pub c2_uf: f64,
    pub esr2: f64,
    pub cint_uf: f64,
    pub from: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LightLoad {
    /// The output's rise with no load (times its nominal voltage).
    pub rise: f64,
    /// The share of the rated current the rising path gives at 10 % load.
    pub frac: f64,
    pub from: String,
}

/// What holds for the whole series.
#[derive(Clone, Debug, Deserialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    pub part_prefix: String,
    /// The data sheet's link; `{part}` is replaced by the part number.
    pub datasheet: String,
    pub source: String,
    pub checked: String,
    pub power_w: f64,
    pub fsw_hz: f64,
    pub iso_pf: f64,
    pub iso_ohm: f64,
    pub iso_test_vdc: f64,
    pub iso_continuous_v: f64,
    /// %/%.
    pub line_reg: f64,
    pub min_load_pct: f64,
    pub light_load: LightLoad,
    pub ripple: Ripple,
    pub max_cap_uf: f64,
    pub t_min: f64,
    pub t_max: f64,
    pub inputs: Vec<Input>,
    pub envelopes: Vec<Envelope>,
    pub efficiency_loads: Vec<f64>,
    pub efficiency: Vec<Curve>,
    #[serde(default)]
    pub remarks: Vec<String>,
    /// "all", or the part numbers to bundle.
    #[serde(default)]
    pub bundle: serde_json::Value,
    pub rows: Vec<Row>,
}

/// One row of the selection guide.
#[derive(Clone, Debug, Deserialize)]
pub struct Row {
    pub part: String,
    /// Two outputs (±vout, each `iout_ma`).
    #[serde(default)]
    pub dual: bool,
    pub vin: f64,
    pub vout: f64,
    pub iout_ma: f64,
    /// Input current at rated load (mA).
    pub iin_ma: f64,
    pub lr_typ: f64,
    pub lr_max: f64,
    pub ripple_typ: f64,
    pub ripple_max: f64,
    pub eff_min: f64,
    pub eff_typ: f64,
    pub startup_us: f64,
    /// The case's rise above the air at full load (°C).
    #[serde(default)]
    pub case_rise: Option<f64>,
}

/// The model's values for one part: per output, EMF `e` behind `r`, and the light-load path `ep` behind `rp` (all at the
/// nominal input; both EMFs scale with the input). Losses are `pr · (l0 + l1 x + l2 x²)`, `x` the load (all outputs together)
/// as a share of the rated one.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub e: f64,
    pub r: f64,
    pub ep: f64,
    pub rp: f64,
    /// The rated current of one output (A) and the rated power of all (W).
    pub ir: f64,
    pub pr: f64,
    pub l: [f64; 3],
    /// The output at full and at 10 % load (V), from the envelope and the load regulation.
    pub v100: f64,
    pub v10: f64,
    /// The efficiency line the losses come from ("MEJ2S05 の黒") and its points scaled to the row's typ: (load %, %).
    pub curve: String,
    pub eff: Vec<(f64, f64)>,
    /// The ripple's frequency (Hz), the peak of the output's ripple current at full load (A, per output) and of the input's.
    pub f_ripple: f64,
    pub ripple_out: f64,
    pub ripple_in: f64,
}

impl Model {
    /// One output's voltage at `i` (A) and the nominal input: the two paths' currents add up to `i`, each falling linearly
    /// with the voltage until it stops at zero.
    pub fn v_at(&self, i: f64) -> f64 {
        // the light-load path alone while the main one is off (above e), both below
        let v_both = (self.e / self.r + self.ep / self.rp - i) / (1.0 / self.r + 1.0 / self.rp);
        if v_both <= self.e { v_both } else { (self.ep - i * self.rp).max(0.0) }
    }

    /// The efficiency (0..1) at load share `x` (each output at `x` of its rated current).
    pub fn eff_at(&self, x: f64, outputs: usize) -> f64 {
        let i = x * self.ir;
        let pout = self.v_at(i) * i * outputs as f64;
        let loss = self.pr * (self.l[0] + self.l[1] * x + self.l[2] * x * x);
        pout / (pout + loss)
    }
}

fn g(x: f64) -> String {
    crate::fit::num::g(x, 6)
}

impl Series {
    pub fn load(path: &Path) -> Result<Series, String> {
        let t = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&t).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The bundled series (`crates/part-lib/isodcdc/`).
    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().filter_map(|t| serde_json::from_str(t).ok()).collect()
    }

    /// The rows to bundle.
    pub fn bundle_rows(&self) -> Vec<&Row> {
        match &self.bundle {
            serde_json::Value::String(s) if s == "all" => self.rows.iter().collect(),
            serde_json::Value::Array(a) => self.rows.iter().filter(|r| a.iter().any(|n| n.as_str() == Some(r.part.as_str()))).collect(),
            _ => vec![],
        }
    }

    /// The part's file name without `.part.json` ("MEJ2S0509SC_SIP-7").
    pub fn file_stem(&self, part: &str) -> String {
        format!("{part}_SIP-7")
    }

    fn input(&self, r: &Row) -> Result<&Input, String> {
        self.inputs.iter().find(|i| (i.nominal - r.vin).abs() < 1e-9).ok_or_else(|| format!("{}: 入力 {} V の行がシリーズの inputs にありません", r.part, g(r.vin)))
    }

    fn envelope(&self, r: &Row) -> Result<&Envelope, String> {
        self.envelopes
            .iter()
            .find(|e| e.parts.iter().any(|p| p == &r.part))
            .or_else(|| self.envelopes.iter().find(|e| e.parts.is_empty()))
            .ok_or_else(|| format!("{}: 出力の許容範囲 (envelopes) がありません", r.part))
    }
}

/// The figure's start for a row: "MEJ2" + S/D + the input code.
fn figure_of(r: &Row) -> String {
    r.part.chars().take(7).collect()
}

/// The model of one row.
pub fn model(s: &Series, r: &Row) -> Result<Model, String> {
    let err = |what: &str| format!("{}: {what}", r.part);
    if !(r.vout > 0.0 && r.iout_ma > 0.0 && r.lr_typ > 0.0 && r.eff_typ > 0.0) {
        return Err(err("出力電圧・電流・負荷変動・効率は正の値で"));
    }
    let env = s.envelope(r)?;
    let ir = r.iout_ma * 1e-3;
    let outputs = if r.dual { 2.0 } else { 1.0 };
    let pr = r.vout * ir * outputs;
    // full load in the middle of the envelope, 10 % load the load regulation above it
    let v100 = r.vout * (1.0 + (env.hi100 + env.lo100) / 200.0);
    let v10 = v100 * (1.0 + r.lr_typ / 100.0);
    // the light-load path gives `frac` of the rated current at the 10 % voltage
    let ep = s.light_load.rise * r.vout;
    if !(ep > v10 && s.light_load.frac > 0.0 && s.light_load.frac < 0.1) {
        return Err(err("light_load: rise は 10 % の負荷の電圧より高く、frac は 0〜0.1 で"));
    }
    let rp = (ep - v10) / (s.light_load.frac * ir);
    let ip = |v: f64| ((ep - v) / rp).max(0.0);
    let (m10, m100) = (0.1 * ir - ip(v10), ir - ip(v100));
    let rr = (v10 - v100) / (m100 - m10);
    let e = v100 + rr * m100;
    // the efficiency line of the row's figure whose full-load value is nearest the row's typ
    let fig = figure_of(r);
    let loads = &s.efficiency_loads;
    let curve = s
        .efficiency
        .iter()
        .filter(|c| c.figure == fig && c.points.len() == loads.len() && c.points.last().copied().flatten().is_some())
        .min_by(|a, b| {
            let d = |c: &Curve| (c.points.last().copied().flatten().unwrap_or(0.0) - r.eff_typ).abs();
            d(a).total_cmp(&d(b))
        })
        .ok_or_else(|| err(&format!("効率の図 {fig}XXSC の、100 % の値のある線がありません")))?;
    let full = curve.points.last().copied().flatten().unwrap_or(1.0);
    let eff: Vec<(f64, f64)> = loads.iter().zip(&curve.points).filter_map(|(&l, p)| p.map(|p| (l, p * r.eff_typ / full))).collect();
    if eff.len() < 3 {
        return Err(err("効率の線の点が 3 つより少ない"));
    }
    // losses / pr at each point, least squares in l0 + l1 x + l2 x²
    let mut m = Model { e, r: rr, ep, rp, ir, pr, l: [0.0; 3], v100, v10, curve: format!("{fig} の{}", curve.line), eff: eff.clone(), f_ripple: 0.0, ripple_out: 0.0, ripple_in: 0.0 };
    let (mut a, mut b) = ([[0.0; 3]; 3], [0.0; 3]);
    for &(l, eta) in &eff {
        let x = l / 100.0;
        let pout = m.v_at(x * ir) * x * ir * outputs;
        let loss = pout * (100.0 / eta - 1.0) / pr;
        let f = [1.0, x, x * x];
        for i in 0..3 {
            b[i] += f[i] * loss;
            for j in 0..3 {
                a[i][j] += f[i] * f[j];
            }
        }
    }
    m.l = solve3(a, b).ok_or_else(|| err("効率の点から損失の式が決まりません"))?;
    ripple(s, r, &mut m)?;
    Ok(m)
}

/// The ripple's sources. The output's: a sine current that gives the row's typ (p-p) across the data sheet's test circuit at
/// full load, in parallel with the module's own capacitance, the load and both paths' resistances. The input's: a sine of
/// the same phase that, with the input current the output's ripple voltage moves (through the output's power and the
/// losses), gives the series' reflected ripple (p-p).
fn ripple(s: &Series, r: &Row, m: &mut Model) -> Result<(), String> {
    let vn = s.input(r)?.nominal;
    let outputs = if r.dual { 2.0 } else { 1.0 };
    m.f_ripple = s.ripple.harmonic * s.fsw_hz;
    let w = 2.0 * std::f64::consts::PI * m.f_ripple;
    let (rq, xq) = (s.ripple.esr2, -1.0 / (w * s.ripple.c2_uf * 1e-6));
    let d = rq * rq + xq * xq;
    // the output's admittance at the ripple's frequency, and the voltage per ampere of ripple current (Z = 1 / Y)
    let (gy, by) = (m.ir / m.v100 + 1.0 / m.r + 1.0 / m.rp + rq / d, w * (s.ripple.c1_uf + s.ripple.cint_uf) * 1e-6 - xq / d);
    let y2 = gy * gy + by * by;
    let (zr, zi) = (gy / y2, -by / y2);
    m.ripple_out = r.ripple_typ * 1e-3 / 2.0 / y2.sqrt().recip();
    // the input current per volt of the output's ripple, at full load
    let i = m.ir;
    let di = -(1.0 / m.r + 1.0 / m.rp);
    let k = (outputs * (i + m.v100 * di) + m.pr * (m.l[1] + 2.0 * m.l[2]) * di / m.ir) / vn;
    let (a, b) = (k * m.ripple_out * zr, k * m.ripple_out * zi);
    let target = s.input(r)?.reflected_ripple_ma * 1e-3 / 2.0;
    if target < b.abs() {
        return Err(format!("{}: 入力に戻るリップル {} mA が、出力のリップルの分より小さく、合わせられません", r.part, g(target * 2e3)));
    }
    m.ripple_in = -a + (target * target - b * b).sqrt();
    Ok(())
}

/// Gaussian elimination of a 3 x 3 system.
fn solve3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for c in 0..3 {
        let p = (c..3).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        a.swap(c, p);
        b.swap(c, p);
        if a[c][c].abs() < 1e-15 {
            return None;
        }
        for i in c + 1..3 {
            let f = a[i][c] / a[c][c];
            let pivot = a[c];
            for (x, p) in a[i].iter_mut().zip(pivot).skip(c) {
                *x -= f * p;
            }
            b[i] -= f * b[c];
        }
    }
    let mut x = [0.0; 3];
    for i in (0..3).rev() {
        x[i] = (b[i] - (i + 1..3).map(|j| a[i][j] * x[j]).sum::<f64>()) / a[i][i];
    }
    Some(x)
}

/// The subcircuit. Pins: single `vinp vinm voutm voutp` (1 2 5 7), dual `vinp vinm voutm com voutp` (1 2 5 6 7).
pub fn subckt(s: &Series, r: &Row, m: &Model) -> Result<String, String> {
    let vn = s.input(r)?.nominal;
    let name = &r.part;
    let k = format!("(max(V(vinp,vinm),0)/{})", g(vn));
    // one output's current out of `p` into `n` (`p` the higher side)
    let out = |p: &str, n: &str| format!("(max({k}*{}-V({p},{n}),0)/{}+max({k}*{}-V({p},{n}),0)/{})", g(m.e), g(m.r), g(m.ep), g(m.rp));
    let mut t = String::new();
    let pins = if r.dual { "vinp vinm voutm com voutp" } else { "vinp vinm voutm voutp" };
    t += &format!(".subckt {name} {pins}\n");
    t += &format!(
        "* unregulated isolated DC-DC ({} {}): the output follows the input ({} %/%), {} V at {} mA at the nominal {} V\n",
        s.maker,
        s.series,
        g(s.line_reg),
        g((m.v100 * 1e4).round() / 1e4),
        g(r.iout_ma),
        g(vn)
    );
    t += &format!("* main path: {} V behind {} ohm; light load: {} V behind {} ohm (the output rises below {} % load); neither sinks\n", g(m.e), g(m.r), g(m.ep), g(m.rp), g(s.min_load_pct));
    let w = format!("{}*time", g(2.0 * std::f64::consts::PI * m.f_ripple));
    // the rectifier's pulses as a sine current into the output, in proportion to the output's current, and the module's own
    // capacitance across it
    let ripple = |p: &str, n: &str, tag: &str| {
        format!(
            "Br{tag} {n} {p} I={}*min({}/{},1.5)*sin({w})\nCo{tag} {p} {n} {}u\n",
            g(m.ripple_out),
            out(p, n),
            g(m.ir),
            g(s.ripple.cint_uf)
        )
    };
    t += &format!(
        "* ripple: {} Hz ({} x the switching), {} A peak at full load into {} uF of its own (assumed): {} mVp-p across the data sheet's {} uF + {} uF ({} ohm) at full load; the input draws {} A peak at full load\n",
        g(m.f_ripple),
        g(s.ripple.harmonic),
        g((m.ripple_out * 1e6).round() / 1e6),
        g(s.ripple.cint_uf),
        g(r.ripple_typ),
        g(s.ripple.c1_uf),
        g(s.ripple.c2_uf),
        g(s.ripple.esr2),
        g(m.ripple_in)
    );
    let (io, pout) = if r.dual {
        t += &format!("Bop com voutp I={}\n", out("voutp", "com"));
        t += &format!("Bon voutm com I={}\n", out("com", "voutm"));
        t += &ripple("voutp", "com", "p");
        t += &ripple("com", "voutm", "n");
        t += "Rcom com voutm 1G\n";
        (format!("({}+{})", out("voutp", "com"), out("com", "voutm")), format!("(V(voutp,com)*{}+V(com,voutm)*{})", out("voutp", "com"), out("com", "voutm")))
    } else {
        t += &format!("Bo voutm voutp I={}\n", out("voutp", "voutm"));
        t += &ripple("voutp", "voutm", "");
        (out("voutp", "voutm"), format!("V(voutp,voutm)*{}", out("voutp", "voutm")))
    };
    let outputs = if r.dual { 2.0 } else { 1.0 };
    let x = format!("({io}/{})", g(m.ir * outputs));
    t += &format!(
        "* input: the output's power and the losses {} W x ({} + {} x + {} x^2), x the load's share (from the efficiency figure, {})\n",
        g(m.pr),
        g(m.l[0]),
        g(m.l[1]),
        g(m.l[2]),
        m.curve
    );
    t += &format!(
        "Bi vinp vinm I=({pout}+{}*({}*{k}*{k}+{}*{x}+{}*{x}*{x}))/max(V(vinp,vinm),{})\n",
        g(m.pr),
        g(m.l[0]),
        g(m.l[1]),
        g(m.l[2]),
        g(vn * 0.1)
    );
    t += &format!("Bri vinp vinm I={}*min({x},1.5)*sin({w})\n", g(m.ripple_in));
    t += &format!("* the barrier: {} pF and {} ohm\nCiso vinm voutm {}p\nRiso vinm voutm {}\n", g(s.iso_pf), g(s.iso_ohm), g(s.iso_pf), g(s.iso_ohm));
    t += &format!(".ends {name}\n");
    Ok(t)
}

/// One comparison of the model with the data sheet: (what, at, data sheet, model, unit, aimed at).
pub type Check = (String, String, f64, f64, String, bool);

/// The model against the row: the load regulation, the full-load efficiency and input current, the efficiency line's points.
pub fn checks(s: &Series, r: &Row, m: &Model) -> Result<Vec<Check>, String> {
    let vn = s.input(r)?.nominal;
    let outputs = if r.dual { 2 } else { 1 };
    let mut c: Vec<Check> = vec![];
    let lr = (m.v_at(0.1 * m.ir) / m.v_at(m.ir) - 1.0) * 100.0;
    c.push(("負荷変動".into(), "10 → 100 % の負荷".into(), r.lr_typ, lr, "%".into(), true));
    c.push(("出力電圧".into(), "100 % の負荷 (許容範囲の中央)".into(), m.v100, m.v_at(m.ir), "V".into(), true));
    let eta = m.eff_at(1.0, outputs);
    c.push(("効率".into(), "100 % の負荷".into(), r.eff_typ, eta * 100.0, "%".into(), true));
    let iin = m.v_at(m.ir) * m.ir * outputs as f64 / eta / vn * 1e3;
    c.push(("入力電流".into(), "100 % の負荷 (表の値。効率の typ とわずかに合わない)".into(), r.iin_ma, iin, "mA".into(), false));
    for &(l, e) in &m.eff {
        if l < 100.0 {
            c.push(("効率".into(), format!("{} % の負荷 ({})", g(l), m.curve), e, m.eff_at(l / 100.0, outputs) * 100.0, "%".into(), true));
        }
    }
    Ok(c)
}

fn link(s: &Series, part: &str) -> String {
    s.datasheet.replace("{part}", part)
}

/// The part for one row.
pub fn make(s: &Series, r: &Row) -> Result<PartDef, String> {
    let err = |what: &str| format!("{}: {what}", r.part);
    let inp = s.input(r)?;
    let m = model(s, r)?;
    let text = subckt(s, r, &m)?;
    let pm = if r.dual { "±" } else { "" };
    let loss_full = m.pr * (m.l[0] + m.l[1] + m.l[2]);
    let theta = r.case_rise.map(|k| (k / loss_full).round());
    let checks = checks(s, r, &m)?;
    let worst = checks.iter().filter(|c| c.5).map(|c| ((c.3 / c.2 - 1.0) * 100.0).abs()).fold(0.0, f64::max);
    let desc = format!(
        "{maker} {part} 絶縁型 DC-DC コンバータ {vin}V → {pm}{vout}V {pm}{io}mA ({pw}W、SIP-7、ピン1=+VIN 2=−VIN 5=−VOUT {pin6}7=+VOUT)。入力と出力が {iso}kVDC で絶縁されていて、出力は入力と別の GND になる。安定化なし: 出力は入力に比例し (1 %/%)、負荷で {lr} % 下がる。負荷が {min} % より軽いと出力が上がり、無負荷で 2 倍近くになるので、{min} % 以上の負荷をつなぐ (出力のコンデンサは {cap}µF まで)。{series} シリーズのデータシートの表と図から作った、スイッチングを平均した等価モデル (リップルは正弦波で足してある)",
        maker = s.maker,
        part = r.part,
        vin = g(r.vin),
        vout = g(r.vout),
        io = g(r.iout_ma),
        pw = g(s.power_w),
        pin6 = if r.dual { "6=0V " } else { "" },
        iso = g(s.iso_test_vdc / 1000.0),
        lr = g(r.lr_typ),
        min = g(s.min_load_pct),
        cap = g(s.max_cap_uf),
        series = s.series,
    );
    let mut limits = vec![
        format!("データシートの表と図の値から作った、スイッチングを平均した等価モデルにリップルを足したものです (メーカーのモデルではありません)。出典: {}。", s.source),
        format!(
            "出力: 全負荷で許容範囲の図 ({}) の中央の {} V、10 % の負荷でその負荷変動 typ {} % 上。入力の電圧に比例します (線間変動 {} %/%)。",
            s.envelope(r)?.from,
            g((m.v100 * 1000.0).round() / 1000.0),
            g(r.lr_typ),
            g(s.line_reg)
        ),
        format!("軽い負荷: {} % を切ると出力が上がり、無負荷で {} 倍に近づきます ({})。", g(s.min_load_pct), g(s.light_load.rise), s.light_load.from),
        format!("入力: 出力の電力に損失を足した電力を取ります。損失は効率の図の {} の形を表の typ {} % に合わせて 2 次式にしたものです (表との差は最大 {:.1} %)。", m.curve, g(r.eff_typ), worst),
        format!("絶縁: 入力と出力の間は {} pF と {} GΩ だけです (絶縁の破壊・耐圧はモデルにありません)。", g(s.iso_pf), g(s.iso_ohm / 1e9)),
        format!(
            "リップル: スイッチング ({} kHz) の {} 倍の {} kHz の正弦波の電流を出力に流し (負荷の電流に比例)、データシートの測り方 ({}) で typ {} mVp-p になる大きさにしました。モジュールの中の出力のコンデンサ {} µF は仮定です (データシートに無い)。入力からは定格の負荷で typ {} mAp-p を取ります。過渡解析の刻みは 1 µs 以下に。実物の細いスパイク (20 MHz まで) はありません。",
            g(s.fsw_hz / 1000.0),
            g(s.ripple.harmonic),
            g(m.f_ripple / 1000.0),
            s.ripple.from,
            g(r.ripple_typ),
            g(s.ripple.cint_uf),
            g(inp.reflected_ripple_ma)
        ),
        format!("モデルにないもの: 起動の遅れ (typ {} µs)・温度・短絡の保護 (出力の電流に上限がありません)・絶縁を通る共通のノイズ。", g(r.startup_us)),
    ];
    if r.dual {
        limits.push("2 つの出力は同じ形で、互いの影響 (クロスレギュレーション) はありません。".into());
    }
    let mut rows = vec![
        json!({"name": "入力電圧", "value": format!("{}〜{}V (最大定格 {}V)", g(inp.min), g(inp.max), g(inp.abs_max))}),
        json!({"name": "出力", "value": format!("{pm}{}V {pm}{}mA ({}W)", g(r.vout), g(r.iout_ma), g(s.power_w)), "condition": format!("{}〜{} °C", g(s.t_min), g(s.t_max))}),
        json!({"name": "効率", "value": format!("{} % (最小 {} %)", g(r.eff_typ), g(r.eff_min)), "condition": "定格の負荷"}),
        json!({"name": "負荷変動", "value": format!("{} % (最大 {} %)", g(r.lr_typ), g(r.lr_max)), "condition": "10 → 100 % の負荷"}),
        json!({"name": "リップルとノイズ", "value": format!("{} mVp-p (最大 {})", g(r.ripple_typ), g(r.ripple_max))}),
        json!({"name": "最小の負荷", "value": format!("定格の {} %", g(s.min_load_pct))}),
        json!({"name": "出力のコンデンサ", "value": format!("{}µF まで", g(s.max_cap_uf))}),
        json!({"name": "絶縁", "value": format!("{}VDC 1 秒・連続 {}V・{}pF", g(s.iso_test_vdc), g(s.iso_continuous_v), g(s.iso_pf))}),
        json!({"name": "入力のヒューズ", "value": format!("{} (遅断)", inp.fuse)}),
        json!({"name": "起動時間", "value": format!("{} µs", g(r.startup_us)), "condition": format!("出力 {}µF", g(s.max_cap_uf))}),
    ];
    if let Some(k) = r.case_rise {
        rows.push(json!({"name": "ケースの温度上昇", "value": format!("{} °C", g(k)), "condition": "定格の負荷・自然空冷"}));
    }
    let mut pins = vec![
        json!({"number": "1", "name": "+VIN", "side": "left", "kind": "power_in"}),
        json!({"number": "2", "name": "-VIN", "side": "left", "kind": "power_in"}),
        json!({"number": "7", "name": "+VOUT", "side": "right", "kind": "power_out"}),
    ];
    let mut sim_pins = vec!["1", "2", "5"];
    if r.dual {
        pins.push(json!({"number": "6", "name": "0V", "side": "right", "kind": "passive"}));
        pins.push(json!({"number": "5", "name": "-VOUT", "side": "right", "kind": "power_out"}));
        sim_pins.push("6");
    } else {
        pins.push(json!({"number": "5", "name": "-VOUT", "side": "right", "kind": "passive"}));
    }
    sim_pins.push("7");
    let mut pads = vec![];
    for (pin, n) in [("1", 0.0), ("2", 1.0), ("5", 4.0), ("6", 5.0), ("7", 6.0)] {
        if pin == "6" && !r.dual {
            continue;
        }
        let shape = if pin == "1" { "rect" } else { "circle" };
        pads.push(json!({"pin": pin, "x": n * 2.54, "y": 0.0, "shape": shape, "w": 1.8, "h": 1.8, "drill": 1.0}));
    }
    let part = json!({
        "name": r.part,
        "category": "絶縁DC-DC",
        "description": desc,
        "prefix": "PS",
        "footprint_name": if r.dual { "Murata_SIP-7_D" } else { "Murata_SIP-7_S" },
        "pins": pins,
        "package": {"type": "explicit", "pads": pads},
        // the data sheet's mechanical dimensions (SIP-7, all ±0.25): the body 19.50 long and 9.80 thick, pin 1 2.13 from its
        // end and the row of pins 2.67 from its front face; 12.50 tall on a stand-off of 0.40 min
        "body": {"shape": "rect", "w": 19.5, "h": 9.8, "x": 7.62, "y": 2.23, "mark": "dot", "mark_pin": "1"},
        "height": 12.9,
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": r.part,
            "text": text,
            "pins": sim_pins,
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} {} のデータシート ({}) のセレクションガイド・許容範囲の図・効率の図 ({})", s.maker, s.series, s.source, m.curve)}
        },
        "ratings": {
            "t_max": 130,
            "theta_ja": theta,
            "rows": rows
        },
        "datasheet": link(s, &r.part)
    });
    serde_json::from_value(part).map_err(|e| err(&e.to_string()))
}

/// The part's file text, as the bundled parts are written (pretty JSON and a newline).
pub fn to_text(p: &PartDef) -> String {
    serde_json::to_string_pretty(p).unwrap_or_default() + "\n"
}

/// Write the part into `dir` as `<part>_SIP-7.part.json`.
pub fn write(dir: &Path, s: &Series, p: &PartDef) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.part.json", s.file_stem(&p.name)));
    std::fs::write(&path, to_text(p)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

const BUNDLED: &[&str] = &[include_str!("../isodcdc/MEJ2.isodcdc.json")];

#[cfg(test)]
mod tests {
    use super::*;

    fn mej2() -> Series {
        Series::bundled().into_iter().find(|s| s.series == "MEJ2").expect("the bundled MEJ2 table")
    }

    /// MEJ2S0509SC: the envelope's middle at full load, the load regulation, the efficiency's typ, the light-load rise.
    #[test]
    fn mej2s0509sc_lands_on_its_row() {
        let s = mej2();
        let r = s.rows.iter().find(|r| r.part == "MEJ2S0509SC").unwrap();
        let m = model(&s, r).unwrap();
        assert!((m.v_at(m.ir) - 9.0 * 0.975).abs() < 1e-9, "{}", m.v_at(m.ir));
        assert!((m.v_at(0.1 * m.ir) / m.v_at(m.ir) - 1.08).abs() < 1e-9);
        assert!((m.eff_at(1.0, 1) * 100.0 - 78.0).abs() < 1.0, "{}", m.eff_at(1.0, 1));
        assert!(m.v_at(0.0) > 1.9 * 9.0 * 0.95, "no load: {}", m.v_at(0.0));
        assert!(m.v_at(0.05 * m.ir) < 9.0 * 1.15, "5 % load: {}", m.v_at(0.05 * m.ir));
    }

    /// Every row makes a part whose checks are within a few percent, and the bundled files are what `make` writes.
    #[test]
    fn every_row_makes_a_part_close_to_its_table_and_the_bundled_ones_are_current() {
        let s = mej2();
        for r in &s.rows {
            let m = model(&s, r).unwrap();
            for c in checks(&s, r, &m).unwrap().iter().filter(|c| c.5) {
                let e = (c.3 / c.2 - 1.0) * 100.0;
                assert!(e.abs() < 4.0, "{} {} {}: {} vs {} ({e:.1} %)", r.part, c.0, c.1, c.3, c.2);
            }
            let p = make(&s, r).unwrap();
            let stem = s.file_stem(&r.part);
            let bundled = crate::EXAMPLES.iter().find(|(n, _)| *n == stem).unwrap_or_else(|| panic!("{stem} は EXAMPLES にありません"));
            assert_eq!(bundled.1.replace("\r\n", "\n"), to_text(&p), "{stem}: ccad fit で書き直す");
        }
    }
}
