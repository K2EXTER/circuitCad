//! Bypass capacitors that fight each other (AA7): above its own resonance a capacitor is a coil (its ESL and the way to it). A
//! big one that has turned into a coil and a small one that is still a capacitor make a parallel resonance, and at that frequency
//! the supply's impedance is higher than with either alone. For every net with capacitors of different values to GND:
//!
//! - the impedance of the capacitors together over 10 kHz〜200 MHz, from their models (with the DC on them, for a ceramic that
//!   shrinks under it), and its peaks; Q is the peak over the reactance of the two sides, which are equal there;
//! - each peak against a target (the ripple allowed over the step of the load current);
//! - changes tried on the numbers: the small ones the same value as the big one, more of the small ones, a value in between, and a
//!   resistor's worth of loss.
//!
//! No board is needed: the way from a capacitor to the net is a figure (`mount`, 1 nH), and a capacitor drawn without ESR or ESL
//! gets a usual one, which is told. What the board's planes add comes on top.

use crate::circuit::{Circuit, Element};
use crate::dc::DcResult;
use crate::impedance::{impedance_analysis, z_extrema};
use crate::waveform::Waveform;
use crate::{format_value, parse_part_value, AcSettings, AcSweep};
use sch_core::{extract, Schematic};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AntiresSettings {
    /// The impedance no peak should pass (Ω).
    pub target: f64,
    /// The way from each capacitor to the net and back (H): its pads, vias and short traces.
    pub mount: f64,
}

impl Default for AntiresSettings {
    fn default() -> Self {
        Self { target: 0.5, mount: 1e-9 }
    }
}

/// A capacitor on the net.
#[derive(Clone, Debug, PartialEq)]
pub struct BankCap {
    pub refdes: String,
    /// The capacitance as its value says (F).
    pub farad: f64,
    /// Usual figures put in because the drawing has none: ESR (Ω), ESL (H).
    pub esr_guess: Option<f64>,
    pub esl_guess: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Peak {
    pub freq: f64,
    pub ohm: f64,
    /// The peak over the reactance of either side.
    pub q: f64,
    /// The part that is mostly the coil there, and the one that is mostly the capacitor.
    pub coil: String,
    pub cap: String,
    pub over: bool,
}

/// A change tried on the numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Remedy {
    pub label: String,
    /// The highest peak left (Ω; 0 when none is left).
    pub peak: f64,
    pub curve: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BankCheck {
    pub net: String,
    pub caps: Vec<BankCap>,
    pub freq: Vec<f64>,
    /// |Z| of the capacitors together (Ω).
    pub ohm: Vec<f64>,
    pub peaks: Vec<Peak>,
    pub remedies: Vec<Remedy>,
    pub summary: String,
    pub hint: String,
}

impl BankCheck {
    /// The highest peak past the target.
    pub fn worst(&self) -> Option<&Peak> {
        self.peaks.iter().filter(|p| p.over).max_by(|a, b| a.ohm.total_cmp(&b.ohm))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AntiresReport {
    pub checks: Vec<BankCheck>,
    pub notes: Vec<String>,
}

type Cx = (f64, f64);

fn inv((a, b): Cx) -> Cx {
    let d = (a * a + b * b).max(1e-60);
    (a / d, -b / d)
}

/// The usual ESR and ESL of a capacitor of this value: a chip ceramic, or an electrolytic from 33 µF up.
fn usual(farad: f64) -> (f64, f64) {
    match farad {
        c if c >= 33e-6 => (0.3, 8e-9),
        c if c >= 0.9e-6 => (5e-3, 0.7e-9),
        c if c >= 50e-9 => (20e-3, 0.6e-9),
        c if c >= 5e-9 => (60e-3, 0.6e-9),
        _ => (150e-3, 0.6e-9),
    }
}

/// The impedance of a capacitor with the usual losses, with `extra` Ω in series.
fn usual_z(farad: f64, extra: f64, mount: f64, freq: &[f64]) -> Vec<Cx> {
    let (r, l) = usual(farad);
    freq.iter().map(|f| (r + extra, std::f64::consts::TAU * f * (l + mount) - 1.0 / (std::f64::consts::TAU * f * farad))).collect()
}

/// |Z| of impedances in parallel, over frequency.
fn parallel(zs: &[&Vec<Cx>]) -> Vec<f64> {
    (0..zs.first().map_or(0, |z| z.len()))
        .map(|i| {
            let y = zs.iter().map(|z| inv(z[i])).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
            1.0 / y.0.hypot(y.1).max(1e-30)
        })
        .collect()
}

/// The highest peak of a curve (Ω; 0 without one).
fn top(freq: &[f64], ohm: &[f64]) -> f64 {
    z_extrema(freq, ohm, 1.0).iter().filter(|e| e.peak).map(|e| e.ohm).fold(0.0, f64::max)
}

/// The capacitor's own impedance, from its elements in `c`, with `volts` across it.
fn own_z(c: &Circuit, name: &str, net: &str, volts: f64, ac: &AcSettings) -> Option<(Vec<Cx>, bool, bool)> {
    let inside = format!("{name}.");
    let mut one = c.clone();
    one.elements.retain(|e| e.name() == name || e.name().starts_with(&inside));
    let has = |f: fn(&Element) -> bool| one.elements.iter().any(f);
    let (r, l) = (has(|e| matches!(e, Element::Resistor { .. })), has(|e| matches!(e, Element::Inductor { .. })));
    // the supply's voltage through a coil no test current passes
    let (at, held) = (one.node(net), one.node("#hold"));
    one.add(Element::VSource { name: "#V".into(), p: held, n: 0, wave: Waveform::Dc(volts), ac: None });
    one.add(Element::Inductor { name: "#L".into(), a: held, b: at, l: 1e6 });
    let z = impedance_analysis(&one, net, None, &[], ac).ok()?;
    Some((z.z.iter().map(|z| (z.re, z.im)).collect(), r, l))
}

fn eng(x: f64, unit: &str) -> String {
    format!("{}{unit}", format_value((x * 1e15).round() / 1e15).replace("Meg", "M"))
}

/// Three figures are enough for people.
fn round3(x: f64) -> f64 {
    if x <= 0.0 {
        return x;
    }
    let p = 10f64.powf(2.0 - x.log10().floor());
    (x * p).round() / p
}

/// `dc` gives the voltage on each net, for the ceramics that lose capacitance under it (0 V without it).
pub fn bypass_check(sch: &Schematic, c: &Circuit, dc: Option<&DcResult>, s: &AntiresSettings) -> Result<AntiresReport, String> {
    let flat = sch.flat();
    let nets = extract(&flat);
    let gnd = nets.iter().find(|n| n.name == "GND").ok_or("GND のネットがありません")?;
    let on_gnd = |r: &str| gnd.pins.iter().any(|p| p.refdes == r);
    let ac = AcSettings { fstart: 10e3, fstop: 200e6, sweep: AcSweep::Decade(60) };
    let mut report = AntiresReport::default();
    for net in nets.iter().filter(|n| n.name != "GND") {
        let mut caps: Vec<(BankCap, Vec<Cx>)> = vec![];
        let mut freq: Vec<f64> = vec![];
        for p in &net.pins {
            let Some(part) = flat.components.iter().find(|x| x.refdes == p.refdes) else { continue };
            if part.sim_only || crate::asbuilt::value_kind(part) != Some('C') || part.pins().len() != 2 || !on_gnd(&p.refdes) || caps.iter().any(|(k, _)| k.refdes == p.refdes) {
                continue;
            }
            let Ok((farad, _)) = parse_part_value(&part.value) else { continue };
            let volts = dc.and_then(|d| d.voltage(&net.name)).unwrap_or(0.0);
            let Some((mut z, has_r, has_l)) = own_z(c, &p.refdes, &net.name, volts, &ac) else { continue };
            if freq.is_empty() {
                freq = grid(&ac, z.len());
            }
            let (r, l) = usual(farad);
            let (esr_guess, esl_guess) = ((!has_r).then_some(r), (!has_l).then_some(l));
            for (z, f) in z.iter_mut().zip(&freq) {
                z.0 += esr_guess.unwrap_or(0.0);
                z.1 += std::f64::consts::TAU * f * (esl_guess.unwrap_or(0.0) + s.mount);
            }
            caps.push((BankCap { refdes: p.refdes.clone(), farad, esr_guess, esl_guess }, z));
        }
        let (small, big) = caps.iter().fold((f64::INFINITY, 0.0f64), |(a, b), (k, _)| (a.min(k.farad), b.max(k.farad)));
        if caps.len() < 2 || big < 1.5 * small {
            continue;
        }
        caps.sort_by(|a, b| b.0.farad.total_cmp(&a.0.farad));
        report.checks.push(check(&net.name, &caps, &freq, s));
    }
    if report.checks.is_empty() {
        return Err("値の違うコンデンサが 2 個以上、GND との間に並んだネットがありません (同じ値だけなら、反共振は起きません)".into());
    }
    let guessed: Vec<&str> = report.checks.iter().flat_map(|k| &k.caps).filter(|k| k.esr_guess.is_some() || k.esl_guess.is_some()).map(|k| k.refdes.as_str()).collect();
    if !guessed.is_empty() {
        report.notes.push(format!("{} は ESR・ESL が書かれていないので、よくある値で計算しました (1 µF 以上のセラミック 5 mΩ・0.7 nH、100 nF 20 mΩ・0.6 nH、33 µF 以上の電解 0.3 Ω・8 nH)。値に「100n ESR=20m ESL=0.6n」と書くか、ライブラリの型番の部品にすると、実物に近くなります", guessed.join("・")));
    }
    report.notes.push(format!("コンデンサまでの配線とビアは、1 個あたり {} と見ています。基板の電源のベタと IC の中の容量は入っていません", eng(s.mount, "H")));
    report.checks.sort_by(|a, b| b.worst().map_or(0.0, |p| p.ohm).total_cmp(&a.worst().map_or(0.0, |p| p.ohm)));
    Ok(report)
}

/// The frequencies of an AC run with `n` points (a logarithmic grid from start to stop).
fn grid(ac: &AcSettings, n: usize) -> Vec<f64> {
    (0..n).map(|i| ac.fstart * (ac.fstop / ac.fstart).powf(i as f64 / (n.max(2) - 1) as f64)).collect()
}

fn check(net: &str, caps: &[(BankCap, Vec<Cx>)], freq: &[f64], s: &AntiresSettings) -> BankCheck {
    let all: Vec<&Vec<Cx>> = caps.iter().map(|c| &c.1).collect();
    let ohm = parallel(&all);
    let peaks: Vec<Peak> = z_extrema(freq, &ohm, 1.0)
        .iter()
        .filter(|e| e.peak)
        .map(|e| {
            let i = freq.iter().position(|f| *f >= e.freq * (1.0 - 1e-9)).unwrap_or(0);
            // the susceptances of the coils and of the capacitors are equal here
            let b: Vec<f64> = caps.iter().map(|(_, z)| inv(z[i]).1).collect();
            let coils: f64 = b.iter().filter(|x| **x < 0.0).map(|x| -x).sum();
            let least = (0..b.len()).min_by(|&p, &q| b[p].total_cmp(&b[q])).unwrap_or(0);
            let most = (0..b.len()).max_by(|&p, &q| b[p].total_cmp(&b[q])).unwrap_or(0);
            Peak { freq: e.freq, ohm: e.ohm, q: e.ohm * coils, coil: caps[least].0.refdes.clone(), cap: caps[most].0.refdes.clone(), over: e.ohm > s.target }
        })
        .collect();
    let worst = peaks.iter().filter(|p| p.over).max_by(|a, b| a.ohm.total_cmp(&b.ohm));
    let mut remedies = vec![];
    if let Some(w) = worst {
        let by = |r: &str| caps.iter().find(|c| c.0.refdes == r).expect("a part of the bank");
        let (coil, cap) = (by(&w.coil), by(&w.cap));
        // the capacitors as small as the one that makes the peak
        let small: Vec<&(BankCap, Vec<Cx>)> = caps.iter().filter(|c| c.0.farad <= cap.0.farad * 1.01).collect();
        let names = small.iter().map(|c| c.0.refdes.as_str()).collect::<Vec<_>>().join("・");
        let rest: Vec<&Vec<Cx>> = caps.iter().filter(|c| c.0.farad > cap.0.farad * 1.01).map(|c| &c.1).collect();
        let mut try_it = |label: String, zs: Vec<&Vec<Cx>>| {
            let curve = parallel(&zs);
            remedies.push(Remedy { label, peak: top(freq, &curve), curve });
        };
        let same: Vec<&Vec<Cx>> = rest.iter().copied().chain(small.iter().map(|_| &coil.1)).collect();
        try_it(format!("{names} を {} と同じ {} にそろえる", w.coil, eng(coil.0.farad, "F")), same);
        try_it(format!("{names} と同じ {} を 3 倍の数に増やす", eng(cap.0.farad, "F")), all.iter().copied().chain(small.iter().flat_map(|c| [&c.1, &c.1])).collect());
        // a value in between, when the two are more than a decade apart
        if coil.0.farad > 12.0 * cap.0.farad {
            let mid = crate::valuefit::Series::E6.values(coil.0.farad * 1e-3, coil.0.farad * 1e3).into_iter().min_by_key(|v| (((v / (coil.0.farad * cap.0.farad).sqrt()).ln().abs()) * 1e6) as i64).unwrap_or(cap.0.farad);
            let z = usual_z(mid, 0.0, s.mount, freq);
            try_it(format!("間の値の {} を 1 個足す", eng(mid, "F")), all.iter().copied().chain([&z]).collect());
        }
        // loss: about the reactance at the peak, in series with a capacitor large enough to be a short there
        let x = w.ohm / w.q.max(1e-9);
        let r = crate::e24(x, false);
        let big = coil.0.farad.max(10.0 * cap.0.farad).min(10e-6);
        let z = usual_z(big, r, s.mount, freq);
        try_it(format!("{} と {} の直列を 1 組足す (ESR が {} くらいのコンデンサ 1 個でも)", eng(big, "F"), eng(r, "Ω"), eng(r, "Ω")), all.iter().copied().chain([&z]).collect());
        remedies.retain(|r| r.peak < 0.75 * w.ohm);
        remedies.sort_by(|a, b| a.peak.total_cmp(&b.peak));
    }
    let list = caps.iter().map(|c| format!("{} {}", c.0.refdes, eng(c.0.farad, "F"))).collect::<Vec<_>>().join("・");
    let (summary, hint) = match worst {
        Some(w) => (
            format!(
                "{} のコイル分と {} の容量が {} で反共振し、インピーダンスが {} に上がります (目標 {})",
                w.coil,
                w.cap,
                eng(round3(w.freq), "Hz"),
                eng(round3(w.ohm), "Ω"),
                eng(s.target, "Ω")
            ),
            format!(
                "{net} のコンデンサ: {list}。{} はこの周波数ではもうコイルとして働き、{} はまだコンデンサなので、2 つが並列の共振 (反共振) を作ります (Q {:.1})。IC の電流がこの周波数の成分を持つと、電源が大きく揺れます。小さい値を 1 個だけ混ぜるより、同じ値をいくつも並べるか、損失 (ESR) のあるものを足すほうが平らになります{}",
                w.coil,
                w.cap,
                w.q,
                match remedies.first() {
                    Some(r) if r.peak > 0.0 => format!("。いちばん効くのは「{}」で、山は {} になります", r.label, eng(round3(r.peak), "Ω")),
                    Some(r) => format!("。いちばん効くのは「{}」で、山は無くなります", r.label),
                    None => String::new(),
                }
            ),
        ),
        None => (
            match peaks.iter().max_by(|a, b| a.ohm.total_cmp(&b.ohm)) {
                Some(p) => format!("反共振の山は {} で {}。目標 {} の下です", eng(round3(p.freq), "Hz"), eng(round3(p.ohm), "Ω"), eng(s.target, "Ω")),
                None => "反共振の山はありません".into(),
            },
            format!("{net} のコンデンサ: {list}"),
        ),
    };
    BankCheck { net: net.into(), caps: caps.iter().map(|c| c.0.clone()).collect(), freq: freq.to_vec(), ohm, peaks, remedies, summary, hint }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::from_schematic;
    use sch_core::{Kind, Label};

    fn rail(caps: &[&str]) -> Schematic {
        let mut s = Schematic::default();
        let mut put = |kind: Kind, value: &str, x: i32| {
            let i = s.add(kind, (x, 20), 0);
            s.components[i].value = value.into();
            for ((_, pos), n) in s.components[i].pins().into_iter().zip(["3V3", "GND"]) {
                s.labels.push(Label { pos, text: n.into() });
            }
        };
        put(Kind::VSource, "3.3", 20);
        for (k, c) in caps.iter().enumerate() {
            put(Kind::Capacitor, c, 40 + 20 * k as i32);
        }
        s
    }

    fn run(caps: &[&str], target: f64) -> Result<AntiresReport, String> {
        let s = rail(caps);
        bypass_check(&s, &from_schematic(&s).unwrap(), None, &AntiresSettings { target, mount: 1e-9 })
    }

    #[test]
    fn the_peak_is_where_and_as_high_as_the_two_parts_say() {
        // the 10 µF is 5 mΩ + 1.7 nH there, the 100 nF 20 mΩ + 1.6 nH + 100 nF: L = 3.3 nH and 100 nF in a loop with 25 mΩ
        let r = run(&["10u ESR=5m ESL=0.7n", "100n ESR=20m ESL=0.6n"], 0.3).unwrap();
        let k = &r.checks[0];
        assert_eq!(k.peaks.len(), 1, "{:?}", k.peaks);
        let p = &k.peaks[0];
        let f0 = 1.0 / (std::f64::consts::TAU * (3.3e-9 * 100e-9f64).sqrt());
        assert!((p.freq / f0 - 1.0).abs() < 0.04, "{} vs {f0}", p.freq);
        // |Z| = |Z1·Z2| / R of the loop, each side the reactance of 1.7 nH at f0
        let x = std::f64::consts::TAU * f0 * 1.7e-9;
        assert!((p.ohm / (x * x / 25e-3) - 1.0).abs() < 0.12, "{} vs {}", p.ohm, x * x / 25e-3);
        assert_eq!((p.coil.as_str(), p.cap.as_str(), p.over), ("C1", "C2", true));
        assert!(k.summary.contains("反共振"), "{}", k.summary);
        assert!(!r.notes[0].contains("書かれていない"));
        // the same value twice has no peak at all
        assert!(k.remedies[0].peak < 0.5 * p.ohm, "{:?}", k.remedies.iter().map(|r| (&r.label, r.peak)).collect::<Vec<_>>());
        assert!(k.remedies.iter().any(|r| r.label.contains("そろえる") && r.peak == 0.0));
    }

    #[test]
    fn a_lossy_electrolytic_makes_no_peak_and_a_wide_target_passes() {
        let r = run(&["100u ESR=0.3 ESL=8n", "10u ESR=5m ESL=0.7n"], 0.5).unwrap();
        assert!(r.checks[0].worst().is_none() && r.checks[0].remedies.is_empty(), "{:?}", r.checks[0].peaks);
        assert!(run(&["10u ESR=5m ESL=0.7n", "100n ESR=20m ESL=0.6n"], 5.0).unwrap().checks[0].summary.contains("下です"));
    }

    #[test]
    fn plain_capacitors_get_the_usual_losses_and_equal_ones_are_left_alone() {
        let r = run(&["10u", "100n", "1n"], 0.5).unwrap();
        assert!(r.notes[0].contains("C1・C2・C3"), "{:?}", r.notes);
        assert_eq!(r.checks[0].peaks.len(), 2);
        assert!(run(&["100n", "100n"], 0.5).unwrap_err().contains("同じ値だけ"));
    }
}
