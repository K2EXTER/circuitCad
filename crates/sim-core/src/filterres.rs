//! The resonance check of supply filters (O3): an LC filter — a coil or a ferrite bead in the supply line and the capacitors after
//! it to GND — is a second-order low pass with a peak at f0 = 1/(2π√(LC)). With low-loss parts (an MLCC, a bead below its
//! resistive range) the peak is tall: noise near f0 comes out bigger than it went in. For every such filter of the sheet:
//!
//! - the transfer V(out)/V(in) over 10 Hz〜100 MHz, with the circuit's own load: the height of the peak above the DC gain, its
//!   frequency and Q (a 1 V AC source on the input net, or a 1 A test current into it when no source sits there: the ratio is
//!   the same, since the filter is the only way from one net to the other);
//! - the filter's output impedance (all sources off) and its peak, ≈ Q·Z0, which gives the characteristic impedance
//!   Z0 = √(L/C) = peak / Q and so the equivalent L and C;
//! - two dampings, each tried in the circuit: a capacitor Cd = 4·C in series with Rd = 0.61·Z0 across the output (an electrolytic
//!   whose ESR is Rd, Erickson's optimum for n = 4: the output impedance peaks at √((2+n)/2n)·Z0 = 0.87·Z0), and a resistor Z0 across the coil
//!   (simplest, but the filter then falls at 20 dB/decade above f0 instead of 40);
//! - when the output feeds a DC-DC converter, Middlebrook's condition: the converter's input looks like a negative resistance
//!   −Vin²/Pin, and the filter's output impedance must stay well below it (here by 10 dB) or the loop of the converter can
//!   oscillate. Pin is the mean of V(out)·I(coil) over the second half of the last transient run.
//!
//! Every switching converter is taken out of the circuit first (its operating point is no state it sits in); with a transient
//! run, its output net is held at the run's mean voltage instead, so the parts after it see their real bias.

use crate::ac::{ac_analysis, AcSettings, AcSweep, C64};
use crate::circuit::{Circuit, Element};
use crate::impedance::impedance_analysis;
use crate::spectrum::stats;
use crate::supplynoise::{capacitor, dcdc_pins, supply_chain};
use crate::tran::TranResult;
use crate::waveform::Waveform;
use sch_core::{extract, Component, Kind, Schematic};

/// A coil or a ferrite bead in a supply line and the capacitors from its output side to GND.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub part: String,
    pub input: String,
    pub output: String,
    pub caps: Vec<String>,
    /// The switching converters whose input is the filter's output (Middlebrook's condition applies).
    pub feeds: Vec<String>,
    /// The coil and capacitors that are ideal (a plain L without DCR=, a plain C without ESR=): no loss to damp the peak.
    pub lossless: Vec<String>,
}

/// One damping tried in the circuit.
#[derive(Clone, Debug, PartialEq)]
pub struct Damping {
    /// What to add, in words.
    pub label: String,
    /// The resistor (Ω) and, for the R-C across the output, the capacitor (F).
    pub r: f64,
    pub c: Option<f64>,
    /// The peak of the transfer above its DC gain with this damping (dB, 0 when there is none).
    pub peak_db: f64,
    /// The peak of the output impedance with it (Ω).
    pub zout_peak: f64,
    /// The transfer at 10·f0 with it (dB): how much the filter still takes off.
    pub hf_db: f64,
    /// The transfer with it, in dB over `FilterCheck::freq`.
    pub curve: Vec<f64>,
}

/// Middlebrook's condition for a filter in front of a DC-DC converter.
#[derive(Clone, Debug, PartialEq)]
pub struct Middlebrook {
    pub converter: String,
    /// The converter's input voltage and power (mean over the second half of the transient run).
    pub vin: f64,
    pub pin: f64,
    /// |Rin| = Vin² / Pin: the size of the converter's negative input resistance (Ω).
    pub rin: f64,
    /// 20·log10(|Rin| / the filter's output impedance peak): at least 10 dB is safe.
    pub margin_db: f64,
    /// The same with the R-C damping.
    pub damped_margin_db: Option<f64>,
    /// The output capacitance (the coil kept) that gives 10 dB with the R-C damping, when it is short of it.
    pub c_needed: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilterCheck {
    pub filter: Filter,
    /// The frequencies of the curves (Hz) and the transfer V(out)/V(in) relative to its DC gain (dB).
    pub freq: Vec<f64>,
    pub gain_db: Vec<f64>,
    /// The peak: frequency (Hz) and height above the DC gain (dB); 0 dB when the curve only falls.
    pub f0: f64,
    pub peak_db: f64,
    /// Q ≈ the peak's height as a ratio (at least 0.5).
    pub q: f64,
    /// The filter's output impedance peak (Ω, near f0) and the characteristic impedance √(L/C) (Ω).
    pub zout_peak: f64,
    pub z0: f64,
    /// The equivalent coil and capacitor (H, F), from f0 and Z0.
    pub l: f64,
    pub c: f64,
    /// The transfer at 10·f0 (dB).
    pub hf_db: f64,
    /// R-C across the output, then R across the coil; empty when the peak is low already.
    pub damping: Vec<Damping>,
    pub middlebrook: Option<Middlebrook>,
    /// One line: the peak and what to add, or that it is fine (the whole story is `hint`).
    pub summary: String,
    pub hint: String,
}

impl FilterCheck {
    /// The peak is tall enough to matter (2 dB, Q ≈ 1.26).
    pub fn rings(&self) -> bool {
        self.peak_db >= 2.0
    }
    /// Middlebrook's condition fails or has less than 10 dB to spare.
    pub fn middlebrook_tight(&self) -> bool {
        self.middlebrook.as_ref().is_some_and(|m| m.margin_db < MARGIN_DB)
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct FilterReport {
    pub checks: Vec<FilterCheck>,
    pub notes: Vec<String>,
}

const MARGIN_DB: f64 = 10.0;
/// Cd / C of the R-C damping and Erickson's optimum Rd / Z0 and peak Zout / Z0 for it.
const N_DAMP: f64 = 4.0;

fn rd_ratio(n: f64) -> f64 {
    ((2.0 + n) * (4.0 + 3.0 * n) / (2.0 * n * n * (4.0 + n))).sqrt()
}

/// The output impedance's peak over Z0 with the optimum Rd.
fn damped_peak_ratio(n: f64) -> f64 {
    ((2.0 + n) / (2.0 * n)).sqrt()
}

fn eng(x: f64, unit: &str) -> String {
    format!("{}{unit}", crate::format_value(x))
}

/// A coil or a bead: an inductor, or a two-pin part named L・FB・FL.
fn coil_like(c: &Component) -> bool {
    match c.kind {
        Kind::Inductor => true,
        Kind::Custom => c.custom.as_ref().is_some_and(|s| s.pins.len() == 2 && matches!(s.prefix.to_ascii_uppercase().as_str(), "L" | "FB" | "FL")),
        _ => false,
    }
}

/// The sheet has a switching converter (the check then wants the last transient run).
pub fn has_converter(sch: &Schematic) -> bool {
    sch.flat().components.iter().any(|c| dcdc_pins(c).is_some())
}

/// The filters of the sheet: every coil or bead between two supply nets that has capacitors to GND on its output side, its
/// direction from the way up to a voltage source. A DC-DC's own coil (one end on its SW net) is not a filter.
pub fn find_filters(sch: &Schematic) -> Vec<Filter> {
    let flat = sch.flat();
    let s = &*flat;
    let nets = extract(s);
    let net_of = |r: &str, pin: &str| nets.iter().find(|n| n.pins.iter().any(|p| p.refdes == r && p.pin == pin)).map(|n| n.name.clone());
    let dcdcs: Vec<(String, Option<String>, Option<String>)> = s
        .components
        .iter()
        .filter_map(|c| dcdc_pins(c).map(|(sw, vin)| (c.refdes.clone(), net_of(&c.refdes, &sw), net_of(&c.refdes, &vin))))
        .collect();
    let caps_on = |net: &str| -> Vec<String> {
        s.components
            .iter()
            .filter(|c| capacitor(c))
            .filter(|c| {
                let ns: Vec<Option<String>> = c.pins().iter().map(|(p, _)| net_of(&c.refdes, p)).collect();
                ns.iter().any(|n| n.as_deref() == Some(net)) && ns.iter().any(|n| n.as_deref() == Some("GND"))
            })
            .map(|c| c.refdes.clone())
            .collect()
    };
    let before = |net: &str| -> Option<String> {
        let ch = supply_chain(sch, net).ok()?;
        (ch.len() >= 2).then(|| ch[ch.len() - 2].0.clone())
    };
    let mut out = vec![];
    for c in s.components.iter().filter(|c| coil_like(c)) {
        let pins = c.pins();
        let (Some(a), Some(b)) = (pins.first().and_then(|(p, _)| net_of(&c.refdes, p)), pins.get(1).and_then(|(p, _)| net_of(&c.refdes, p))) else { continue };
        if a == "GND" || b == "GND" || a == b || dcdcs.iter().any(|(_, sw, _)| sw.as_deref() == Some(a.as_str()) || sw.as_deref() == Some(b.as_str())) {
            continue;
        }
        let (input, output) = if before(&b).as_deref() == Some(a.as_str()) {
            (a, b)
        } else if before(&a).as_deref() == Some(b.as_str()) {
            (b, a)
        } else {
            // no way up to a source: the side with capacitors is the output
            match (caps_on(&a).is_empty(), caps_on(&b).is_empty()) {
                (true, false) => (a, b),
                (false, true) => (b, a),
                _ => continue,
            }
        };
        let caps = caps_on(&output);
        if caps.is_empty() {
            continue;
        }
        let lossless = std::iter::once(c)
            .chain(s.components.iter().filter(|x| caps.contains(&x.refdes)))
            .filter(|x| {
                let v = x.value.to_ascii_uppercase();
                (x.kind == Kind::Inductor && !v.contains("DCR=")) || (x.kind == Kind::Capacitor && !v.contains("ESR="))
            })
            .map(|x| x.refdes.clone())
            .collect();
        let feeds = dcdcs.iter().filter(|(_, _, vin)| vin.as_deref() == Some(output.as_str())).map(|(r, _, _)| r.clone()).collect();
        out.push(Filter { part: c.refdes.clone(), input, output, caps, feeds, lossless });
    }
    out
}

fn of_part(name: &str, part: &str) -> bool {
    name.eq_ignore_ascii_case(part) || name.len() > part.len() && name[..part.len()].eq_ignore_ascii_case(part) && name.as_bytes()[part.len()] == b'.'
}

/// The circuit for the small-signal runs: every DC-DC taken out (and its output net held at the transient run's mean, when
/// there is one), no AC excitation.
fn quiet_circuit(sch: &Schematic, circuit: &Circuit, tran: Option<&TranResult>, notes: &mut Vec<String>) -> Circuit {
    let flat = sch.flat();
    let nets = extract(&flat);
    let mut c = circuit.clone();
    for comp in flat.components.iter().filter(|c| dcdc_pins(c).is_some()) {
        c.elements.retain(|e| !of_part(e.name(), &comp.refdes));
        // its coil's far side: the output net
        let (sw, _) = dcdc_pins(comp).unwrap();
        let sw_net = nets.iter().find(|n| n.pins.iter().any(|p| p.refdes == comp.refdes && p.pin == sw));
        let out_net = sw_net.and_then(|n| {
            n.pins.iter().find_map(|p| {
                let l = flat.components.iter().find(|x| x.refdes == p.refdes && coil_like(x))?;
                nets.iter().find(|m| m.name != n.name && m.pins.iter().any(|q| q.refdes == l.refdes)).map(|m| m.name.clone())
            })
        });
        // the converter holds its output (its loop makes it a low impedance): a source at the run's mean, or at 0 V
        let Some(net) = out_net else { continue };
        let Some(k) = c.names.iter().position(|x| *x == net) else { continue };
        let mean = tran.and_then(|t| {
            let end = t.time.last().copied()?;
            stats(&t.time, &t.signal(&format!("V({net})"))?.values, end / 2.0, end).map(|s| s.mean)
        });
        if mean.is_none() {
            notes.push(format!("{} は外して、{net} を 0 V の電源として計算しました (過渡解析を実行すると、その平均の電圧にします)", comp.refdes));
        }
        c.elements.push(Element::vdc(&format!("V_{}", comp.refdes), k, 0, mean.unwrap_or(0.0)));
    }
    for e in c.elements.iter_mut() {
        match e {
            Element::VSource { ac, .. } | Element::ISource { ac, .. } => *ac = None,
            _ => {}
        }
    }
    c
}

fn sweep(f0: f64, f1: f64, ppd: usize) -> AcSettings {
    AcSettings { fstart: f0, fstop: f1, sweep: AcSweep::Decade(ppd) }
}

/// V(out)/V(in) over the sweep: a source on the input net takes the AC, or a test current goes into it.
fn transfer(c: &Circuit, input: usize, output: usize, s: &AcSettings) -> Result<(Vec<f64>, Vec<C64>), String> {
    let mut c = c.clone();
    let src = c.elements.iter_mut().find(|e| matches!(e, Element::VSource { p, n, .. } if (*p == input && *n == 0) || (*n == input && *p == 0)));
    match src {
        Some(Element::VSource { ac, .. }) => *ac = Some((1.0, 0.0)),
        _ => c.elements.push(Element::ISource { name: "Ftest".into(), from: 0, to: input, wave: Waveform::Dc(0.0), ac: Some((1.0, 0.0)) }),
    }
    let r = ac_analysis(&c, s).map_err(|e| e.to_string())?;
    let v = |n: usize| -> Vec<C64> {
        let sg = r.signal(&format!("V({})", c.names[n])).expect("a node signal");
        sg.re.iter().zip(&sg.im).map(|(a, b)| C64::new(*a, *b)).collect()
    };
    let (vi, vo) = (v(input), v(output));
    Ok((r.freq, vo.iter().zip(&vi).map(|(o, i)| if i.abs() > 0.0 { *o / *i } else { C64::new(0.0, 0.0) }).collect()))
}

/// The highest point of `eval` (frequency → value) between `lo` and `hi`: linear sweeps that close in on the top, so a sharp
/// peak (a Q of a hundred is a bandwidth of 1 %) is not missed between the points.
fn zoom_max(eval: impl Fn(f64, f64) -> Result<Vec<(f64, f64)>, String>, mut lo: f64, mut hi: f64) -> Result<(f64, f64), String> {
    let mut best = (lo, f64::MIN);
    for _ in 0..6 {
        let pts = eval(lo, hi)?;
        let Some(k) = pts.iter().enumerate().max_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map(|(k, _)| k) else { break };
        if pts[k].1 > best.1 {
            best = pts[k];
        }
        lo = pts[k.saturating_sub(1)].0;
        hi = pts[(k + 1).min(pts.len() - 1)].0;
        if hi <= lo * (1.0 + 1e-7) {
            break;
        }
    }
    Ok(best)
}

fn linear(lo: f64, hi: f64) -> AcSettings {
    AcSettings { fstart: lo, fstop: hi, sweep: AcSweep::Linear(21) }
}

/// The transfer relative to its first point (dB) over 10 Hz〜100 MHz, and its peak (frequency, dB).
fn peak(c: &Circuit, input: usize, output: usize) -> Result<(Vec<f64>, Vec<f64>, f64, f64), String> {
    let (freq, h) = transfer(c, input, output, &sweep(10.0, 1e8, 20))?;
    let h0 = h.first().map_or(0.0, |x| x.abs());
    if h0 < 1e-6 {
        return Err("低い周波数で出力に何も届きません (フィルタではないか、つながっていません)".into());
    }
    let to_db = |x: &C64| 20.0 * (x.abs().max(1e-30) / h0).log10();
    let db: Vec<f64> = h.iter().map(to_db).collect();
    let (k, _) = db.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
    if k == 0 || k + 1 == freq.len() {
        return Ok((freq.clone(), db.clone(), freq[k], db[k]));
    }
    let (f0, p) = zoom_max(
        |lo, hi| {
            let (f, h) = transfer(c, input, output, &linear(lo, hi))?;
            Ok(f.into_iter().zip(h.iter().map(to_db)).collect())
        },
        freq[k - 1],
        freq[k + 1],
    )?;
    Ok((freq, db, f0, p))
}

fn at(freq: &[f64], v: &[f64], f: f64) -> f64 {
    let k = freq.iter().position(|x| *x >= f).unwrap_or(freq.len() - 1);
    v[k]
}

fn zout(c: &Circuit, output: &str, s: &AcSettings) -> Result<Vec<(f64, f64)>, String> {
    let r = impedance_analysis(c, output, None, &[], s).map_err(|e| e.to_string())?;
    Ok(r.freq.iter().copied().zip(r.mag()).collect())
}

/// The output impedance's peak near `f0` (a third of it to three times).
fn zout_peak(c: &Circuit, output: &str, f0: f64) -> Result<f64, String> {
    let pts = zout(c, output, &sweep(f0 / 3.0, f0 * 3.0, 100))?;
    let k = pts.iter().enumerate().max_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map_or(0, |(k, _)| k);
    let (lo, hi) = (pts[k.saturating_sub(1)].0, pts[(k + 1).min(pts.len() - 1)].0);
    Ok(zoom_max(|lo, hi| zout(c, output, &linear(lo, hi)), lo, hi)?.1.max(pts[k].1))
}

/// √(L/C) from the output impedance a third of `f0` below and three times above it, where the coil and the capacitor are in
/// parallel off resonance: |Z(k·f0)| = Z0·k / |k² − 1| on both sides (the geometric mean of the two evens out the losses).
fn char_impedance(c: &Circuit, output: &str, f0: f64) -> Result<f64, String> {
    let z = |f: f64| zout(c, output, &AcSettings { fstart: f, fstop: f, sweep: AcSweep::Linear(1) }).map(|p| p.first().map_or(0.0, |x| x.1));
    let k: f64 = 3.0;
    let g = (k * k - 1.0) / k;
    Ok((z(f0 / k)? * g * z(f0 * k)? * g).sqrt())
}

/// The mean input power of `converter` over the second half of the run: V(out)·I through the filter's coil.
fn input_power(tran: &TranResult, circuit: &Circuit, f: &Filter) -> Option<(f64, f64)> {
    let v = tran.signal(&format!("V({})", f.output))?;
    let name = circuit.elements.iter().find(|e| matches!(e, Element::Inductor { .. }) && of_part(e.name(), &f.part)).map(|e| e.name().to_string())?;
    let i = tran.signal(&format!("I({name})"))?;
    let end = tran.time.last().copied()?;
    let p: Vec<f64> = v.values.iter().zip(&i.values).map(|(a, b)| a * b).collect();
    let mean = |x: &[f64]| stats(&tran.time, x, end / 2.0, end).map(|s| s.mean);
    Some((mean(&v.values)?, mean(&p)?.abs()))
}

/// The resonance check of every supply filter of the sheet (see the module's doc). `tran` (the last transient run) gives the
/// DC-DC outputs' voltages and the power for Middlebrook's condition; without it those are left out, with a note.
pub fn filter_resonance(sch: &Schematic, circuit: &Circuit, tran: Option<&TranResult>) -> Result<FilterReport, String> {
    let filters = find_filters(sch);
    if filters.is_empty() {
        return Err("電源のフィルタ (コイルかフェライトビーズと、その先から GND へのコンデンサ) が回路図にありません".into());
    }
    let mut notes = vec![];
    let quiet = quiet_circuit(sch, circuit, tran, &mut notes);
    let node = |c: &Circuit, n: &str| c.names.iter().position(|x| x == n);
    let mut checks = vec![];
    for f in filters {
        let (Some(ni), Some(no)) = (node(&quiet, &f.input), node(&quiet, &f.output)) else {
            notes.push(format!("{}: ネットが回路にありません", f.part));
            continue;
        };
        let (freq, gain_db, f0, peak_db) = match peak(&quiet, ni, no) {
            Ok(x) => x,
            Err(e) => {
                notes.push(format!("{}: {e}", f.part));
                continue;
            }
        };
        let q = 10f64.powf(peak_db.max(0.0) / 20.0).max(0.5);
        let zpk = match zout_peak(&quiet, &f.output, f0) {
            Ok(z) => z,
            Err(e) => {
                notes.push(format!("{}: 出力インピーダンスを計算できません: {e}", f.part));
                continue;
            }
        };
        let z0 = match char_impedance(&quiet, &f.output, f0) {
            Ok(z) if z > 0.0 => z,
            _ => zpk / q,
        };
        let w0 = std::f64::consts::TAU * f0;
        let (l, c) = (z0 / w0, 1.0 / (w0 * z0));
        let hf_db = at(&freq, &gain_db, 10.0 * f0);

        // dampings, each tried in the circuit
        let mut damping = vec![];
        if peak_db >= 2.0 {
            let tries: [(String, f64, Option<f64>); 2] = [
                (format!("{} と {} の直列 (ESR がこの値の電解コンデンサ) を {} と GND の間に", eng(N_DAMP * c, "F"), eng(rd_ratio(N_DAMP) * z0, "Ω"), f.output), rd_ratio(N_DAMP) * z0, Some(N_DAMP * c)),
                (format!("{} の抵抗を {} に並列に", eng(z0, "Ω"), f.part), z0, None),
            ];
            for (label, r, cd) in tries {
                let mut d = quiet.clone();
                match cd {
                    Some(cd) => {
                        let m = d.node("__damp");
                        d.elements.push(Element::Resistor { name: "Rdamp".into(), a: no, b: m, r });
                        d.elements.push(Element::Capacitor { name: "Cdamp".into(), a: m, b: 0, c: cd });
                    }
                    None => d.elements.push(Element::Resistor { name: "Rdamp".into(), a: ni, b: no, r }),
                }
                let Ok((fr, db, _, pk)) = peak(&d, ni, no) else { continue };
                let Ok(z) = zout_peak(&d, &f.output, f0) else { continue };
                damping.push(Damping { label, r, c: cd, peak_db: pk.max(0.0), zout_peak: z, hf_db: at(&fr, &db, 10.0 * f0), curve: db });
            }
        }

        // Middlebrook
        let mut middlebrook = None;
        if let Some(conv) = f.feeds.first() {
            match tran.and_then(|t| input_power(t, circuit, &f)) {
                Some((vin, pin)) if pin > 1e-9 && vin > 0.0 => middlebrook = Some(middlebrook_of(conv, vin, pin, zpk, damping.first().map(|d| d.zout_peak), l, c)),
                _ if tran.is_none() => notes.push(format!("{} の入力のフィルタ {}: 過渡解析を実行すると、{conv} の入力の負性抵抗と比べます (Middlebrook の条件)", conv, f.part)),
                _ => notes.push(format!("{} の入力の電力が過渡解析から読めません ({} の電流が記録されていません)", conv, f.part)),
            }
        }

        let summary = summary_for(&f, f0, peak_db, &damping, middlebrook.as_ref());
        let hint = hint_for(&f, f0, peak_db, q, z0, zpk, &damping, middlebrook.as_ref());
        checks.push(FilterCheck { filter: f, freq, gain_db, f0, peak_db, q, zout_peak: zpk, z0, l, c, hf_db, damping, middlebrook, summary, hint });
    }
    if checks.is_empty() {
        return Err(notes.join(" / "));
    }
    Ok(FilterReport { checks, notes })
}

/// Two significant digits (a value to buy, not to compute with).
fn sig2(x: f64) -> f64 {
    if x <= 0.0 {
        return x;
    }
    let p = 10f64.powf(x.log10().floor() - 1.0);
    (x / p).round() * p
}

fn summary_for(f: &Filter, f0: f64, peak_db: f64, damping: &[Damping], mb: Option<&Middlebrook>) -> String {
    let mut s = match damping.first() {
        Some(d) if peak_db >= 2.0 => format!("{} で +{peak_db:.0} dB → {} (ESR {}) を {} に", eng(sig2(f0), "Hz"), eng(sig2(d.c.unwrap_or(0.0)), "F"), eng(sig2(d.r), "Ω"), f.output),
        _ if peak_db >= 2.0 => format!("{} で +{peak_db:.0} dB", eng(sig2(f0), "Hz")),
        _ => "山は抑えられています".to_string(),
    };
    match mb {
        Some(m) if m.margin_db < 0.0 => s += &format!("。{} と発振します", m.converter),
        Some(m) if m.margin_db < MARGIN_DB => s += &format!("。{} と発振の恐れ", m.converter),
        _ => {}
    }
    s
}

/// Middlebrook's condition from the converter's input voltage and power, the filter's output impedance peak (and with the R-C
/// damping) and its L and C.
fn middlebrook_of(converter: &str, vin: f64, pin: f64, zpk: f64, damped_zpk: Option<f64>, l: f64, c: f64) -> Middlebrook {
    let rin = vin * vin / pin;
    let damped = damped_zpk.map(|z| 20.0 * (rin / z).log10());
    let margin_db = 20.0 * (rin / zpk).log10();
    // the damped peak √((2+n)/2n)·Z0' ≤ Rin / 10^(10/20), with Z0' = √(L/C')
    let z0_max = rin / 10f64.powf(MARGIN_DB / 20.0) / damped_peak_ratio(N_DAMP);
    let c_needed = (damped.unwrap_or(margin_db) < MARGIN_DB).then(|| l / (z0_max * z0_max)).filter(|cn| *cn > c);
    Middlebrook { converter: converter.to_string(), vin, pin, rin, margin_db, damped_margin_db: damped, c_needed }
}

#[allow(clippy::too_many_arguments)]
fn hint_for(f: &Filter, f0: f64, peak_db: f64, q: f64, z0: f64, zpk: f64, damping: &[Damping], mb: Option<&Middlebrook>) -> String {
    let qs = if q >= 100.0 { "Q > 100".to_string() } else { format!("Q ≈ {q:.1}") };
    let times = if q >= 100.0 { "100 倍以上".to_string() } else { format!("{q:.1} 倍") };
    let mut h = if peak_db < 2.0 {
        format!("{} の共振はよく抑えられています (山 {peak_db:.1} dB)。この周波数の雑音を持ち上げません", eng(f0, "Hz"))
    } else {
        let mut h = format!(
            "{} で {peak_db:.0} dB 持ち上げます ({qs}): この近くの雑音は、フィルタを通ると {times}になります。損失の小さい部品 (MLCC・低い周波数のビーズ) どうしの LC は、こうなりがちです。Z0 = √(L/C) ≈ {}",
            eng(f0, "Hz"),
            eng(z0, "Ω")
        );
        if peak_db >= 20.0 && !f.lossless.is_empty() {
            h += &format!(
                "。{} に損失 (コイルの DCR・コンデンサの ESR) が入っていないので、山は実物より高く出ています。値に「10u DCR=30m」「22u ESR=5m」のようにデータシートの値を書くと近くなります",
                f.lossless.join("・")
            );
        }
        if let Some(d) = damping.first() {
            h += &format!("。直し方: {} (山は {:.1} dB に)", d.label, d.peak_db);
        }
        if let Some(d) = damping.get(1) {
            h += &format!("。または {} (山は {:.1} dB。ただし 10·f0 での下げが {:.0} dB に減ります)", d.label, d.peak_db, -d.hf_db);
        }
        h
    };
    if let Some(m) = mb {
        h += &format!("。{} の入力は −{} の負性抵抗 ({:.2} V・{})", m.converter, eng(m.rin, "Ω"), m.vin, eng(m.pin, "W"));
        if m.margin_db >= MARGIN_DB {
            h += &format!("。フィルタの出力インピーダンスはそれより {:.0} dB 低く、Middlebrook の条件を満たします", m.margin_db);
        } else if m.margin_db < 0.0 {
            h += &format!(
                "。フィルタの出力インピーダンスの山 ({}) がそれより大きく、Middlebrook の条件を満たしません: DC-DC の制御とフィルタが合わさって発振します (過渡解析で {} が揺れ続けていないか見てください)",
                eng(zpk, "Ω"),
                f.output
            );
        } else {
            h += &format!(
                "。フィルタの出力インピーダンスの山 ({}) との差は {:.1} dB しかありません (10 dB 以上ほしい): DC-DC の制御とフィルタが合わさって発振することがあります",
                eng(zpk, "Ω"),
                m.margin_db
            );
            if let Some(d) = m.damped_margin_db {
                h += &format!("。上のダンピングで {d:.0} dB");
            }
            if let Some(c) = m.c_needed {
                h += &format!("。足りなければ {} の容量を {} 以上に (コイルはそのまま)", f.output, eng(c, "F"));
            }
            h += "。入力の電圧がいちばん低いとき・負荷がいちばん重いときに |Rin| は最小です";
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supplynoise::tests::sheet;

    fn lc(l: &str, c: &str, rl: &str) -> Schematic {
        sheet(
            &[("V1", Kind::VSource, "5"), ("L1", Kind::Inductor, l), ("C1", Kind::Capacitor, c), ("RL", Kind::Resistor, rl)],
            &[("V1", "1", "IN"), ("V1", "2", "GND"), ("L1", "1", "IN"), ("L1", "2", "OUT"), ("C1", "1", "OUT"), ("C1", "2", "GND"), ("RL", "1", "OUT"), ("RL", "2", "GND")],
        )
    }

    #[test]
    fn rd_ratio_is_ericksons_optimum() {
        assert!((rd_ratio(4.0) - 0.6124).abs() < 1e-3);
    }

    #[test]
    fn an_undamped_lc_peaks_at_its_resonance_and_the_dampings_take_it_down() {
        let s = lc("10u", "22u", "100");
        let c = crate::from_schematic(&s).unwrap();
        let r = filter_resonance(&s, &c, None).unwrap();
        assert_eq!(r.checks.len(), 1);
        let k = &r.checks[0];
        assert_eq!((k.filter.input.as_str(), k.filter.output.as_str()), ("IN", "OUT"));
        // f0 = 1/(2π√(10µ·22µ)) = 10.73 kHz; Z0 = 0.674 Ω; the 100 Ω load gives Q = 100/0.674 ≈ 148 (with no other loss)
        assert!((k.f0 / 10.73e3 - 1.0).abs() < 0.02, "f0 {}", k.f0);
        assert!(k.peak_db > 30.0, "peak {}", k.peak_db);
        assert!((k.z0 / 0.674 - 1.0).abs() < 0.1, "Z0 {}", k.z0);
        assert!((k.l / 10e-6 - 1.0).abs() < 0.1 && (k.c / 22e-6 - 1.0).abs() < 0.1, "L {} C {}", k.l, k.c);
        assert!(k.rings());
        // Erickson's R-C: the output impedance peaks at 0.87·Z0 and the transfer stays within a few dB
        let d = &k.damping[0];
        assert!((d.zout_peak / (damped_peak_ratio(4.0) * 0.674) - 1.0).abs() < 0.05, "damped Zout {}", d.zout_peak);
        assert!(d.peak_db < 5.0, "damped peak {}", d.peak_db);
        // the resistor across the coil: low peak, but less taken off at 10·f0 than the plain LC (40 dB)
        let p = &k.damping[1];
        assert!(p.peak_db < 4.0, "R across L: {}", p.peak_db);
        assert!(k.hf_db < -35.0 && p.hf_db > k.hf_db + 10.0, "hf {} → {}", k.hf_db, p.hf_db);
    }

    #[test]
    fn a_lossy_filter_does_not_ring() {
        // 10 µH and 1 µF: Z0 = 3.16 Ω; the 1 Ω load across the capacitor gives Q = 1 / 3.16
        let s = lc("10u", "1u", "1");
        let c = crate::from_schematic(&s).unwrap();
        let k = &filter_resonance(&s, &c, None).unwrap().checks[0];
        assert!(!k.rings() && k.damping.is_empty(), "peak {}", k.peak_db);
    }

    #[test]
    fn no_filter_is_an_error_in_words() {
        let s = sheet(&[("V1", Kind::VSource, "5"), ("R1", Kind::Resistor, "1k")], &[("V1", "1", "IN"), ("V1", "2", "GND"), ("R1", "1", "IN"), ("R1", "2", "GND")]);
        let c = crate::from_schematic(&s).unwrap();
        assert!(filter_resonance(&s, &c, None).unwrap_err().contains("フィルタ"));
    }

    #[test]
    fn the_part_names_inside_a_model_belong_to_it() {
        assert!(of_part("FB1", "FB1") && of_part("FB1.L1", "fb1") && !of_part("FB10", "FB1"));
    }

    #[test]
    fn middlebrook_compares_the_filter_with_the_converters_negative_resistance() {
        // the sample input_filter_middlebrook: 12 V, 5.16 W (|Rin| = 27.9 Ω) behind 10 µH・10 µF with a 28.6 Ω peak
        let m = middlebrook_of("U1", 12.0, 5.16, 28.6, Some(0.81), 10e-6, 10e-6);
        assert!((m.rin - 27.9).abs() < 0.1 && m.margin_db < 0.0, "{m:?}");
        assert!(m.damped_margin_db.unwrap() > 30.0 && m.c_needed.is_none(), "{m:?}");
        // a 50 W converter at 12 V (|Rin| = 2.9 Ω) needs more capacitance even damped: Z0' ≤ 2.9 / 3.16 / 0.87 = 1.05 Ω
        let m = middlebrook_of("U1", 12.0, 50.0, 28.6, Some(2.0), 10e-6, 1e-6);
        let z0 = (10e-6 / m.c_needed.unwrap()).sqrt();
        assert!((z0 * damped_peak_ratio(4.0) - m.rin / 10f64.sqrt()).abs() < 1e-6, "{m:?}");
    }

    #[test]
    fn the_input_power_is_the_mean_of_v_times_the_coils_current() {
        let mut c = Circuit::new();
        let (a, b) = (c.node("VS"), c.node("VIN"));
        c.elements.push(Element::Inductor { name: "L2".into(), a, b, l: 1e-6 });
        let time: Vec<f64> = (0..=100).map(|k| k as f64 * 1e-6).collect();
        let sig = |name: &str, f: &dyn Fn(f64) -> f64| crate::tran::Signal { name: name.into(), unit: "V", values: time.iter().map(|t| f(*t)).collect() };
        // the first half is the start (ignored); then 12 V and 0.5 A
        let tran = TranResult {
            signals: vec![sig("V(VIN)", &|t| if t < 49.5e-6 { 0.0 } else { 12.0 }), sig("I(L2)", &|t| if t < 49.5e-6 { 3.0 } else { 0.5 })],
            time: time.clone(),
            warnings: vec![],
            retries: 0,
            rejected: 0,
            timing: Default::default(),
        };
        let f = Filter { part: "L2".into(), input: "VS".into(), output: "VIN".into(), caps: vec![], feeds: vec!["U1".into()], lossless: vec![] };
        let (v, p) = input_power(&tran, &c, &f).unwrap();
        assert!((v - 12.0).abs() < 1e-9 && (p - 6.0).abs() < 1e-9, "{v} {p}");
    }
}
