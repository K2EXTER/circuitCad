//! The noise budget of a supply chain (O2): source → DC-DC → filter → LDO → load. The chain is found by walking up from the load's
//! net (a regulator from its output to its input, a DC-DC from its SW net to its input with the coil after it, a two-pin series part
//! — coil, bead, resistor, diode, fuse — from one side to the other) to a voltage source. At every net of the chain:
//!
//! - the switching ripple and its harmonics, from the last transient run: the amplitude spectrum of the window's second half (Hann),
//!   the band's RMS, the line at the switching frequency and the peak-to-peak with the spikes;
//! - each stage's own noise (thermal, shot, 1/f), from a noise analysis of the circuit with every DC-DC (and its coil) replaced by an
//!   ideal source at its output's mean voltage — the operating point of a switching converter is no state it ever sits in, so the
//!   noise analysis of the whole circuit would linearise it anywhere;
//! - the total `√(ripple² + noise²)`, what each stage takes off at the switching frequency, and where a stage raises a part of the
//!   spectrum instead (an LC filter's resonance).

use crate::budget::regulator_pins;
use crate::circuit::{Circuit, Element};
use crate::noise::{noise_analysis, NoiseSettings};
use crate::spectrum::{estimate_frequency, spectrum, stats, Spectrum};
use crate::tran::TranResult;
use crate::{AcSettings, AcSweep};
use sch_core::{extract, Component, Kind, Schematic};

/// How the chain reaches a net from the one before it.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// The chain's start: a voltage source's + terminal.
    Source(String),
    /// A switching converter and the coil after its SW pin.
    DcDc { part: String, coil: Option<String> },
    /// A series part (coil, bead, resistor, diode) and the capacitors from its far side to GND.
    Filter { part: String, caps: Vec<String> },
    /// A linear regulator (LDO).
    Regulator(String),
}

impl Stage {
    /// What the stage is, in words.
    pub fn label(&self) -> String {
        match self {
            Stage::Source(p) => format!("電源 {p}"),
            Stage::DcDc { part, coil: Some(l) } => format!("DC-DC {part} + {l}"),
            Stage::DcDc { part, coil: None } => format!("DC-DC {part}"),
            Stage::Filter { part, caps } if caps.is_empty() => format!("フィルタ {part}"),
            Stage::Filter { part, caps } => format!("フィルタ {part} + {}", caps.join("・")),
            Stage::Regulator(p) => format!("LDO {p}"),
        }
    }
}

/// One net of the chain and what the stage into it did.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainHop {
    pub net: String,
    pub stage: Stage,
    /// Mean voltage over the window (V).
    pub volts: f64,
    /// The ripple in the band from the transient run (V RMS).
    pub ripple_rms: f64,
    /// The line at the switching frequency (V, peak amplitude); 0 without one.
    pub line: f64,
    /// Peak-to-peak over the window, spikes and all (V).
    pub pp: f64,
    /// The own noise in the band (V RMS) and its largest source, when the noise analysis could be run.
    pub noise_rms: Option<f64>,
    pub noise_top: Option<String>,
    /// √(ripple² + noise²).
    pub total_rms: f64,
    /// How much the stage takes off the line at the switching frequency (dB, from the net before).
    pub atten_db: Option<f64>,
    /// Where the stage raises the spectrum it is given instead (frequency, dB of gain), the worst place.
    pub peaking: Option<(f64, f64)>,
    pub hint: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SupplyNoise {
    pub load: String,
    pub f_lo: f64,
    pub f_hi: f64,
    /// The switching frequency (Hz): the DC-DC's SW net, or the strongest line at the chain's start.
    pub fsw: Option<f64>,
    /// Source first, the load's net last.
    pub hops: Vec<ChainHop>,
    /// What sets the noise at the load, and what to do.
    pub verdict: String,
    pub notes: Vec<String>,
}

pub(crate) fn pin_name(c: &Component, number: &str) -> String {
    c.custom.as_ref().and_then(|s| s.pins.iter().find(|p| p.number == number)).map_or(number.to_string(), |p| p.name.to_ascii_uppercase())
}

/// A two-pin part that passes DC from one side to the other (so a filter or a drop in the supply line), not a capacitor.
pub(crate) fn series_part(c: &Component) -> bool {
    match c.kind {
        Kind::Resistor | Kind::Inductor | Kind::Diode => true,
        Kind::Custom => c.custom.as_ref().is_some_and(|s| s.pins.len() == 2 && matches!(s.prefix.to_ascii_uppercase().as_str(), "L" | "FB" | "R" | "D" | "F" | "FL")),
        _ => false,
    }
}

pub(crate) fn capacitor(c: &Component) -> bool {
    c.kind == Kind::Capacitor || c.custom.as_ref().is_some_and(|s| s.pins.len() == 2 && s.prefix.eq_ignore_ascii_case("C"))
}

/// A switching converter, by its pin names: (its SW pin, its input pin), pin numbers.
pub(crate) fn dcdc_pins(c: &Component) -> Option<(String, String)> {
    if c.kind != Kind::Custom {
        return None;
    }
    let pins = c.pins();
    let find = |names: &[&str]| pins.iter().find(|(p, _)| names.contains(&pin_name(c, p).as_str())).map(|(p, _)| p.clone());
    Some((find(&["SW", "LX", "SW1"])?, find(&["VIN", "IN", "PVIN", "VCC"])?))
}

/// The chain from a voltage source to `load` (source first). Errors in words when the net is unknown or no source is reached.
pub fn supply_chain(sch: &Schematic, load: &str) -> Result<Vec<(String, Stage)>, String> {
    let flat = sch.flat();
    let s = &*flat;
    let nets = extract(s);
    let net_of = |r: &str, pin: &str| nets.iter().find(|n| n.pins.iter().any(|p| p.refdes == r && p.pin == pin)).map(|n| n.name.clone());
    let load = nets.iter().find(|n| n.name.eq_ignore_ascii_case(load.trim())).map(|n| n.name.clone()).ok_or_else(|| format!("ネット {load} が回路図にありません"))?;
    if load == "GND" {
        return Err("負荷のネットに GND は選べません。電源の線 (LDO の出力など) を選んでください".into());
    }
    // edges from a net to the one on its source side
    let mut ups: Vec<(String, String, Stage)> = vec![];
    let mut sources: Vec<(String, String)> = vec![];
    for c in &s.components {
        let pins = c.pins();
        let net = |k: usize| pins.get(k).and_then(|(p, _)| net_of(&c.refdes, p));
        match c.kind {
            Kind::VSource => {
                if let (Some(p), Some(n)) = (net(0), net(1))
                    && n == "GND"
                    && p != "GND"
                {
                    sources.push((p, c.refdes.clone()));
                }
            }
            Kind::Custom => {
                // a switching converter first: its SW pin may be marked as a power output, which would make it a regulator
                if let Some((sw, vin)) = dcdc_pins(c).and_then(|(sw, vin)| Some((net_of(&c.refdes, &sw)?, net_of(&c.refdes, &vin)?))) {
                    ups.push((sw, vin, Stage::DcDc { part: c.refdes.clone(), coil: None }));
                } else if let Some((i, o)) = regulator_pins(c) {
                    if let (Some(i), Some(o)) = (net_of(&c.refdes, &i), net_of(&c.refdes, &o)) {
                        ups.push((o, i, Stage::Regulator(c.refdes.clone())));
                    }
                } else if series_part(c)
                    && let (Some(a), Some(b)) = (net(0), net(1))
                    && a != "GND"
                    && b != "GND"
                    && a != b
                {
                    ups.push((a.clone(), b.clone(), Stage::Filter { part: c.refdes.clone(), caps: vec![] }));
                    ups.push((b, a, Stage::Filter { part: c.refdes.clone(), caps: vec![] }));
                }
            }
            _ if series_part(c) => {
                if let (Some(a), Some(b)) = (net(0), net(1))
                    && a != "GND"
                    && b != "GND"
                    && a != b
                {
                    ups.push((a.clone(), b.clone(), Stage::Filter { part: c.refdes.clone(), caps: vec![] }));
                    ups.push((b, a, Stage::Filter { part: c.refdes.clone(), caps: vec![] }));
                }
            }
            _ => {}
        }
    }
    // the shortest way up to a source (breadth first)
    let mut prev: std::collections::HashMap<String, (String, Stage)> = Default::default();
    let mut queue = std::collections::VecDeque::from([load.clone()]);
    let mut seen = std::collections::HashSet::from([load.clone()]);
    let mut top: Option<(String, String)> = None;
    while let Some(n) = queue.pop_front() {
        if let Some((_, src)) = sources.iter().find(|(net, _)| *net == n) {
            top = Some((n.clone(), src.clone()));
            break;
        }
        for (from, to, st) in &ups {
            if *from == n && seen.insert(to.clone()) {
                prev.insert(to.clone(), (n.clone(), st.clone()));
                queue.push_back(to.clone());
            }
        }
    }
    let (start, src) = top.ok_or_else(|| format!("{load} から電源 (GND につながる電圧源) までたどれません。LDO・DC-DC・コイル・ビーズ・抵抗でつながっているか確かめてください"))?;
    // walk down from the source: each net with the stage into it from the one before (`prev` points to the load's side)
    let mut chain = vec![(start.clone(), Stage::Source(src))];
    let mut at = start;
    while let Some((down, st)) = prev.get(&at).cloned() {
        chain.push((down.clone(), st));
        at = down;
    }
    // a DC-DC into its SW net, then its coil: one stage into the coil's far side
    let mut k = 1;
    while k + 1 < chain.len() {
        if let (Stage::DcDc { part, coil: None }, Stage::Filter { part: l, .. }) = (&chain[k].1, &chain[k + 1].1) {
            let merged = Stage::DcDc { part: part.clone(), coil: Some(l.clone()) };
            chain[k + 1].1 = merged;
            chain.remove(k);
        } else {
            k += 1;
        }
    }
    // the capacitors from a filter's far side to GND
    for (net, st) in chain.iter_mut() {
        if let Stage::Filter { caps, .. } = st {
            for c in s.components.iter().filter(|c| capacitor(c)) {
                let pins = c.pins();
                let ns: Vec<Option<String>> = pins.iter().map(|(p, _)| net_of(&c.refdes, p)).collect();
                if ns.iter().any(|n| n.as_deref() == Some(net.as_str())) && ns.iter().any(|n| n.as_deref() == Some("GND")) {
                    caps.push(c.refdes.clone());
                }
            }
        }
    }
    Ok(chain)
}

/// The power in `[lo, hi]` of a Hann-windowed amplitude spectrum, as RMS (the window's noise bandwidth is 1.5 bins).
fn band_rms(sp: &Spectrum, lo: f64, hi: f64) -> f64 {
    (sp.freq.iter().zip(&sp.amp).filter(|(f, _)| **f >= lo && **f <= hi).map(|(_, a)| a * a / 2.0).sum::<f64>() / 1.5).sqrt()
}

/// The largest amplitude within three bins of `f`.
fn line_at(sp: &Spectrum, f: f64) -> f64 {
    let df = sp.freq.get(1).map_or(f, |x| x - sp.freq[0]);
    sp.freq.iter().zip(&sp.amp).filter(|(x, _)| (**x - f).abs() <= 3.0 * df).map(|(_, a)| *a).fold(0.0, f64::max)
}

fn eng(x: f64, unit: &str) -> String {
    format!("{}{unit}", crate::format_value(x))
}

/// The budget of the chain into `load`, from the transient run `tran` of `circuit` (built from `sch`) and noise analyses of it, over
/// the band `f_lo`〜`f_hi` (Hz).
pub fn supply_noise(sch: &Schematic, circuit: &Circuit, tran: &TranResult, load: &str, f_lo: f64, f_hi: f64, temp_c: f64) -> Result<SupplyNoise, String> {
    if !(f_lo > 0.0 && f_hi > f_lo) {
        return Err("帯は 0 より大きく、下の端より上の端を高くしてください (1 MHz は 1Meg と書きます。1M は 1 mHz です)".into());
    }
    let chain = supply_chain(sch, load)?;
    let (t_end, t) = (tran.time.last().copied().unwrap_or(0.0), &tran.time);
    let (t0, t1) = (t_end / 2.0, t_end);
    let wave = |net: &str| tran.signal(&format!("V({net})")).map(|s| s.values.as_slice());
    let mut notes = vec![];
    // the switching frequency
    let dcdc = chain.iter().find_map(|(_, st)| match st {
        Stage::DcDc { part, .. } => Some(part.clone()),
        _ => None,
    });
    let sw_net = dcdc.as_ref().and_then(|p| {
        let flat = sch.flat();
        let nets = extract(&flat);
        let c = flat.components.iter().find(|c| c.refdes == *p)?;
        let pin = c.pins().into_iter().find(|(n, _)| matches!(pin_name(c, n).as_str(), "SW" | "LX" | "SW1"))?.0;
        nets.iter().find(|n| n.pins.iter().any(|q| q.refdes == *p && q.pin == pin)).map(|n| n.name.clone())
    });
    let mut fsw = sw_net.as_deref().and_then(wave).and_then(|v| estimate_frequency(t, v, t0, t1));
    let mut spectra: Vec<Option<(Spectrum, f64)>> = vec![];
    for (net, _) in &chain {
        let Some(v) = wave(net) else {
            spectra.push(None);
            notes.push(format!("{net} の波形が過渡解析にありません (全部のネットを記録して実行し直してください)"));
            continue;
        };
        let pp = stats(t, v, t0, t1).map_or(0.0, |s| s.max - s.min);
        spectra.push(spectrum(t, v, t0, t1).map(|s| (s, pp)));
    }
    if spectra.iter().all(Option::is_none) {
        return Err("最後の過渡解析に、鎖のネットの電圧がありません。過渡解析を実行してから計算してください".into());
    }
    if fsw.is_none() {
        // the strongest line in the band at the first net that has one
        fsw = spectra.iter().flatten().next().and_then(|(sp, _)| sp.freq.iter().zip(&sp.amp).filter(|(f, _)| **f >= f_lo && **f <= f_hi).max_by(|a, b| a.1.total_cmp(b.1)).map(|(f, _)| *f));
    }
    let df = spectra.iter().flatten().next().and_then(|(sp, _)| sp.freq.first().copied()).unwrap_or(0.0);
    if df > f_lo {
        notes.push(format!("過渡解析の後ろ半分が短く、{} より低い周波数は見えません (長く実行すると低い所まで見えます)", eng(df, "Hz")));
    }

    // the own noise: the circuit with each DC-DC (and its coil) an ideal source at its output's mean
    let mut quiet = circuit.clone();
    let mut after_dcdc = 0;
    for (k, (net, st)) in chain.iter().enumerate() {
        if let Stage::DcDc { part, coil } = st {
            let gone = |name: &str| [Some(part), coil.as_ref()].into_iter().flatten().any(|p| name == p || name.starts_with(&format!("{p}.")));
            quiet.elements.retain(|e| !gone(e.name()));
            let v = spectra[k].as_ref().map_or(0.0, |(s, _)| s.stats.mean);
            if let Some(n) = quiet.names.iter().position(|x| x == net) {
                quiet.add(Element::vdc(&format!("V_{part}"), n, 0, v));
            }
            after_dcdc = k;
        }
    }
    let mut noise: Vec<Option<(f64, Option<String>)>> = vec![None; chain.len()];
    for (k, (net, _)) in chain.iter().enumerate().skip(after_dcdc + 1) {
        let st = NoiseSettings { sweep: AcSettings { fstart: f_lo, fstop: f_hi, sweep: AcSweep::Decade(20) }, output: net.clone(), output_ref: None, input: None, temp_c };
        match noise_analysis(&quiet, &st) {
            Ok(r) => noise[k] = Some((r.out_rms, r.contributions.first().filter(|c| c.rms > 0.0).map(|c| crate::noise::source_element(&c.name).to_string()))),
            Err(e) => notes.push(format!("{net} の雑音を計算できません: {e}")),
        }
    }

    // the hops
    let mut hops: Vec<ChainHop> = vec![];
    for (k, (net, stage)) in chain.iter().enumerate() {
        let (ripple_rms, line, pp, volts) = match &spectra[k] {
            Some((sp, pp)) => (band_rms(sp, f_lo, f_hi), fsw.map_or(0.0, |f| line_at(sp, f)), *pp, sp.stats.mean),
            None => (0.0, 0.0, 0.0, 0.0),
        };
        let (noise_rms, noise_top) = noise[k].clone().map_or((None, None), |(r, top)| (Some(r), top));
        let total_rms = (ripple_rms * ripple_rms + noise_rms.unwrap_or(0.0).powi(2)).sqrt();
        let before = k.checked_sub(1).and_then(|j| spectra[j].as_ref());
        let atten_db = match (before, &spectra[k]) {
            (Some((a, _)), Some(_)) if fsw.is_some() && line > 0.0 && !matches!(stage, Stage::DcDc { .. }) => Some(20.0 * (line_at(a, fsw.unwrap()) / line).log10()),
            _ => None,
        };
        // where the stage gives out more than it was given: lines in the band that carry something going in
        let peaking = match (before, &spectra[k]) {
            (Some((a, _)), Some((b, _))) if !matches!(stage, Stage::DcDc { .. }) => {
                let big = a.amp.iter().zip(&a.freq).filter(|(_, f)| **f >= f_lo && **f <= f_hi).map(|(x, _)| *x).fold(0.0, f64::max);
                a.freq
                    .iter()
                    .zip(a.amp.iter().zip(&b.amp))
                    .filter(|(f, (x, _))| **f >= f_lo && **f <= f_hi && **x > 0.05 * big && **x > 1e-7)
                    .map(|(f, (x, y))| (*f, 20.0 * (y / x).log10()))
                    .max_by(|p, q| p.1.total_cmp(&q.1))
                    .filter(|p| p.1 > 2.0)
            }
            _ => None,
        };
        let hint = match stage {
            Stage::Source(_) => "鎖の始まり。この電源そのもののリップルは、電源の波形のとおりです".to_string(),
            Stage::DcDc { .. } => match fsw {
                Some(f) => format!("{} でスイッチング。出力のリップルは {} (振幅)、スパイク込みの p-p {}。後ろの段がこれをどれだけ下げるかが鍵です", eng(f, "Hz"), eng(line, "V"), eng(pp, "V")),
                None => "スイッチングの周波数が分かりません".to_string(),
            },
            Stage::Filter { .. } => {
                let mut h = match atten_db {
                    Some(a) if a < 10.0 => format!("スイッチングの周波数で {a:.0} dB しか下げていません。角の周波数がスイッチングに近いか、コイル・ビーズがその周波数で効いていません (フェライトビーズは数百 kHz ではほとんど抵抗になりません)。LC の L か C を大きくします"),
                    Some(a) => format!("スイッチングの周波数で {a:.0} dB 下げます"),
                    None => "このフィルタの効きは、前のネットにスイッチングの線が無いので測れません".to_string(),
                };
                if let Some((f, g)) = peaking {
                    h += &format!("。ただし {} で {g:.0} dB 持ち上げています (LC の共振)。電解コンデンサ (ESR のある) を並べるか、コイルに抵抗を並べてダンピングします (値は「フィルタの共振の点検」で)", eng(f, "Hz"));
                }
                h
            }
            Stage::Regulator(_) => {
                let mut h = match atten_db {
                    Some(a) => format!("スイッチングの周波数の除去 (PSRR) {a:.0} dB"),
                    None => "前のネットにスイッチングの線が無いので、除去 (PSRR) は測れません".to_string(),
                };
                if let Some(n) = noise_rms {
                    h += &format!("。自分の雑音 {}", eng(n, "V rms"));
                    if ripple_rms > n {
                        h += "。出力にはリップルの方が多く残っています: LDO の PSRR は高い周波数で下がるので、前に LC のフィルタを入れるか、高い周波数の PSRR の高い LDO にします";
                    }
                }
                if let Some((f, g)) = peaking {
                    h += &format!("。{} で {g:.0} dB 持ち上げています", eng(f, "Hz"));
                }
                h
            }
        };
        hops.push(ChainHop { net: net.clone(), stage: stage.clone(), volts, ripple_rms, line, pp, noise_rms, noise_top, total_rms, atten_db, peaking, hint });
    }
    let last = hops.last().unwrap();
    let verdict = match last.noise_rms {
        Some(n) if last.ripple_rms > n => format!(
            "{} では、スイッチングのリップル ({}) が部品の雑音 ({}) より大きく、合計 {}。フィルタの段を足すか、スイッチングの周波数で効く段 (LC・高い周波数の PSRR の高い LDO) を強くすると下がります",
            last.net,
            eng(last.ripple_rms, "V rms"),
            eng(n, "V rms"),
            eng(last.total_rms, "V rms")
        ),
        Some(n) => format!(
            "{} では、部品の雑音 ({}{}) が決め手で、リップルは {} まで下がっています。合計 {}。下げるには雑音の小さい LDO か、雑音を下げるピン (SET・NR) のコンデンサを大きくします",
            last.net,
            eng(n, "V rms"),
            last.noise_top.as_ref().map_or(String::new(), |t| format!("、いちばん多いのは {t}")),
            eng(last.ripple_rms, "V rms"),
            eng(last.total_rms, "V rms")
        ),
        None => format!("{} のリップルは {} (スパイク込みの p-p {})", last.net, eng(last.ripple_rms, "V rms"), eng(last.pp, "V")),
    };
    Ok(SupplyNoise { load: last.net.clone(), f_lo, f_hi, fsw, hops, verdict, notes })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A sheet from parts and the nets they join, as `(ref, pin 1 or 2, net)`; every pin gets a label of its net.
    pub(crate) fn sheet(parts: &[(&str, Kind, &str)], joins: &[(&str, &str, &str)]) -> Schematic {
        let mut s = Schematic::default();
        for (k, (r, kind, v)) in parts.iter().enumerate() {
            s.add(*kind, ((k as i32) * 20, 0), 0);
            let c = s.components.last_mut().unwrap();
            c.refdes = r.to_string();
            c.value = v.to_string();
        }
        for (r, pin, net) in joins {
            let c = s.components.iter().find(|c| c.refdes == *r).unwrap();
            let at = c.pins()[pin.parse::<usize>().unwrap() - 1].1;
            if *net == "GND" {
                s.add(Kind::Ground, at, 0);
            } else {
                s.labels.push(sch_core::Label { pos: at, text: net.to_string() });
            }
        }
        s
    }

    #[test]
    fn the_chain_runs_from_the_source_through_the_filter() {
        // V1 → R1 → A (C1 to GND) → L1 → B (C2 to GND, RL the load)
        let s = sheet(
            &[("V1", Kind::VSource, "5"), ("R1", Kind::Resistor, "1"), ("C1", Kind::Capacitor, "10u"), ("L1", Kind::Inductor, "10u"), ("C2", Kind::Capacitor, "22u"), ("RL", Kind::Resistor, "100")],
            &[("V1", "1", "IN"), ("V1", "2", "GND"), ("R1", "1", "IN"), ("R1", "2", "A"), ("C1", "1", "A"), ("C1", "2", "GND"), ("L1", "1", "A"), ("L1", "2", "B"), ("C2", "1", "B"), ("C2", "2", "GND"), ("RL", "1", "B"), ("RL", "2", "GND")],
        );
        let ch = supply_chain(&s, "b").unwrap();
        let nets: Vec<&str> = ch.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(nets, ["IN", "A", "B"]);
        assert_eq!(ch[0].1, Stage::Source("V1".into()));
        assert_eq!(ch[2].1, Stage::Filter { part: "L1".into(), caps: vec!["C2".into()] });
        assert!(supply_chain(&s, "GND").is_err());
        assert!(supply_chain(&s, "NOPE").is_err());
    }

    #[test]
    fn a_filter_takes_the_ripple_off_and_its_resonance_is_found() {
        // a 100 kHz ripple of 100 mV on 5 V, through an RC (1 Ω... 10 Ω and 10 µF: 1.6 kHz, about −36 dB at 100 kHz)
        let s = sheet(
            &[("V1", Kind::VSource, "SIN(5 0.1 100k)"), ("R1", Kind::Resistor, "10"), ("C1", Kind::Capacitor, "10u"), ("RL", Kind::Resistor, "1k")],
            &[("V1", "1", "IN"), ("V1", "2", "GND"), ("R1", "1", "IN"), ("R1", "2", "OUT"), ("C1", "1", "OUT"), ("C1", "2", "GND"), ("RL", "1", "OUT"), ("RL", "2", "GND")],
        );
        let c = crate::from_schematic(&s).unwrap();
        let tr = crate::transient(&c, &crate::TranSettings { tstop: 2e-3, tstep: 0.2e-6, uic: false }).unwrap();
        let b = supply_noise(&s, &c, &tr, "OUT", 10.0, 1e6, 27.0).unwrap();
        assert_eq!(b.hops.len(), 2);
        assert!((b.fsw.unwrap() / 1e5 - 1.0).abs() < 0.02, "{:?}", b.fsw);
        let (inp, out) = (&b.hops[0], &b.hops[1]);
        assert!((inp.line / 0.1 - 1.0).abs() < 0.05, "{}", inp.line);
        // |H| = 1 / √(1 + (2π f R C)²) at 100 kHz: 0.0159, −36 dB
        let want = 20.0 * (1.0 + (2.0 * std::f64::consts::PI * 1e5 * 10.0 * 10e-6f64).powi(2)).sqrt().log10();
        assert!((out.atten_db.unwrap() - want).abs() < 1.5, "{:?} {want}", out.atten_db);
        // the resistors' own noise: √(4kT R∥RL · Δf)-ish, nV, far under the ripple left
        let n = out.noise_rms.unwrap();
        assert!(n > 1e-9 && n < 1e-6, "{n}");
        assert!(out.ripple_rms > n && b.verdict.contains("リップル"));
        assert!(out.peaking.is_none());
    }
}
