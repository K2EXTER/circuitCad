//! The loop gain of a supply while it switches (AA4), measured the way a frequency response analyser does on the bench: a small signal
//! is put in series with the feedback wire, and the voltages on its two sides are compared, `T = -V(x)/V(y)` (x: the output side, y:
//! the side of the divider). No averaged model is needed: the circuit is the one of the transient run, IC model and all.
//!
//! An analyser sweeps one frequency at a time; here all of them go in together, each a whole number of cycles in the window that is
//! measured, so none of them shows in another. The window is a whole number of switching periods as well: the ripple falls between the
//! tones and does not have to be filtered. The measurement is made twice, the second time with half the signal: where the two do not
//! agree the circuit was not linear enough (or had not settled), the signal is made smaller, and what still differs is marked.
//!
//! One injected voltage gives the loop gain when the driving side is a low impedance and the driven side a high one: the output of a
//! supply and its divider are. `loopgain.rs` (two injections, small-signal) is for circuits that do not switch.

use crate::ac::C64;
use crate::circuit::{Circuit, Element};
use crate::dc::SimError;
use crate::loopgain::BreakDirection;
use crate::settle::{Follower, SettleSettings};
use crate::tran::{TranResult, TranWatch};
use crate::waveform::Waveform;
use std::f64::consts::TAU;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct FraSettings {
    /// Step, limit and load of the run that comes to rest first.
    pub base: SettleSettings,
    /// The resistor of the feedback the signal is put in series with (the upper one of the divider), and its output side.
    pub part: String,
    pub dir: BreakDirection,
    /// The lowest and highest frequency (Hz); None: from 1/200 of the switching frequency to 0.45 of it.
    pub fmin: Option<f64>,
    pub fmax: Option<f64>,
    pub points: usize,
    /// The injected signal, all tones together (rms), as a share of the voltage it is put in series with.
    pub level: f64,
}

impl Default for FraSettings {
    fn default() -> Self {
        Self { base: SettleSettings::default(), part: String::new(), dir: BreakDirection::Auto, fmin: None, fmax: None, points: 30, level: 5e-3 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Fra {
    pub freq: Vec<f64>,
    pub t: Vec<C64>,
    /// How far the two measurements of each point are apart, as a share of `1 + |T|`.
    pub spread: Vec<f64>,
    /// How many points were further apart than `SPREAD` and are left out.
    pub left_out: usize,
    /// The switching frequency (Hz); 0 for a circuit that does not switch.
    pub fsw: f64,
    /// The voltage at the cut (V) and the signal used there (V rms).
    pub volts: f64,
    pub signal: f64,
    /// The time solved in all (s).
    pub solved: f64,
    pub from_net: String,
    pub to_net: String,
    pub element: String,
    pub warnings: Vec<String>,
}

/// A point whose two measurements are further apart than this (a share of 1 + |T|) is left out.
pub const SPREAD: f64 = 0.15;

impl Fra {
    pub fn db(&self) -> Vec<f64> {
        self.t.iter().map(|t| 20.0 * t.abs().max(1e-15).log10()).collect()
    }

    /// Phase in degrees, continuous along the sweep.
    pub fn phase_deg(&self) -> Vec<f64> {
        crate::loopgain::phase_deg_of(&self.t)
    }

}

/// Whether a switching supply is on the sheet: a part that feeds back (a pin FB, SENSE or COMP) and drives a coil from another of its pins.
pub fn has_switching_supply(sch: &sch_core::Schematic) -> bool {
    if crate::filterres::has_converter(sch) {
        return true;
    }
    let flat = sch.flat();
    let nets = sch_core::extract(&flat);
    let coil = |r: &str| flat.components.iter().any(|c| c.refdes == r && c.kind == sch_core::Kind::Inductor);
    flat.components.iter().filter(|c| c.kind == sch_core::Kind::Custom).any(|c| {
        let back: Vec<&str> = c.custom.iter().flat_map(|s| &s.pins).filter(|p| ["FB", "SENSE", "COMP", "FEEDBACK"].iter().any(|k| p.name.to_ascii_uppercase().starts_with(k))).map(|p| p.number.as_str()).collect();
        !back.is_empty() && nets.iter().any(|n| n.pins.iter().any(|p| p.refdes == c.refdes && !back.contains(&p.pin.as_str())) && n.pins.iter().any(|p| coil(&p.refdes)))
    })
}

const SOURCE: &str = "FRA.V";
const NODE: &str = "FRA.y";

/// Whether a coil or a capacitor of the sheet (with its ESR or DCR; not one inside an IC's model) is on the node `n`, leaving out the
/// parts that also touch `but`: the feed-forward capacitor.
fn stores(c: &Circuit, n: usize, but: Option<usize>) -> bool {
    let part = |e: &Element| e.name().split('.').next().unwrap_or_default().to_string();
    let touches = |e: &Element, n: usize| {
        let mut hit = false;
        crate::netcurrent::terminals_of(e, 1.0, |m, _| hit |= m == n);
        hit
    };
    let mut parts: Vec<String> = c.elements.iter().filter(|e| touches(e, n)).map(part).collect();
    parts.dedup();
    parts.iter().any(|p| {
        let of: Vec<&Element> = c.elements.iter().filter(|e| part(e) == *p).collect();
        let passive = of.iter().all(|e| matches!(e, Element::Resistor { .. } | Element::Capacitor { .. } | Element::Inductor { .. }));
        passive && of.iter().any(|e| matches!(e, Element::Capacitor { .. } | Element::Inductor { .. })) && !but.is_some_and(|b| of.iter().any(|e| touches(e, b)))
    })
}

/// The upper resistors of the dividers on an output: one end on a net that feeds a load or a capacitor to ground, the other on a node
/// with a resistor to ground. The first is what the panel offers.
pub fn cut_candidates(c: &Circuit) -> Vec<String> {
    let resistors: Vec<(&str, usize, usize)> = c.elements.iter().filter_map(|e| if let Element::Resistor { name, a, b, .. } = e { (!name.contains('.')).then_some((name.as_str(), *a, *b)) } else { None }).collect();
    let grounded = |n: usize, but: &str| resistors.iter().any(|(r, a, b)| *r != but && ((*a == n && *b == 0) || (*b == n && *a == 0)));
    let held = |n: usize| c.elements.iter().any(|e| matches!(e, Element::VSource { name, p, n: m, .. } if !name.contains('.') && (*p == n || *m == n)));
    resistors
        .iter()
        .filter(|(r, a, b)| *a != 0 && *b != 0 && [(*a, *b), (*b, *a)].iter().any(|(out, fb)| !held(*out) && !held(*fb) && stores(c, *out, None) && !stores(c, *fb, Some(*out)) && grounded(*fb, r)))
        .map(|(r, ..)| r.to_string())
        .collect()
}

/// The circuit with the source in series with `part` on the side of `out`, and with whatever lies in parallel with the part (the
/// feed-forward capacitor), which would carry the loop past the cut.
fn cut(c: &Circuit, part: &str, out: usize, fb: usize) -> Circuit {
    let mut c = c.clone();
    let y = c.node(NODE);
    for e in c.elements.iter_mut() {
        if let Element::Resistor { a, b, .. } | Element::Capacitor { a, b, .. } = e
            && ((*a == out && *b == fb) || (*a == fb && *b == out))
        {
            if *a == out { *a = y } else { *b = y }
        }
    }
    debug_assert!(c.elements.iter().any(|e| e.name() == part));
    c.elements.push(Element::VSource { name: SOURCE.into(), p: y, n: out, wave: Waveform::Dc(0.0), ac: None });
    c
}

/// `count` whole numbers from 1 to `top`, about evenly spread over the decades.
fn tones(top: usize, count: usize) -> Vec<usize> {
    let mut k: Vec<usize> = (0..count).map(|i| (top as f64).powf(i as f64 / (count.max(2) - 1) as f64).round() as usize).collect();
    k.dedup();
    k
}

/// `sum += integral of v(t) e^(-jwt) dt` over a stretch, `v` straight between its samples (Simpson on each piece: exact enough for the
/// dozens of steps there are in a cycle).
fn correlate(t: &[f64], v: &[f64], from: f64, w: f64, sum: &mut C64) {
    let turn = |x: f64| {
        let (s, c) = (w * (x - from)).sin_cos();
        (c, -s)
    };
    let mut a = turn(t[0]);
    for k in 1..t.len() {
        let dt = t[k] - t[k - 1];
        let (m, b) = (turn(0.5 * (t[k] + t[k - 1])), turn(t[k]));
        let vm = 0.5 * (v[k] + v[k - 1]);
        *sum = *sum + C64::new(dt / 6.0 * (v[k - 1] * a.0 + 4.0 * vm * m.0 + v[k] * b.0), dt / 6.0 * (v[k - 1] * a.1 + 4.0 * vm * m.1 + v[k] * b.1));
        a = b;
    }
}

struct Probe<'a, 'b> {
    f: &'b mut Follower<'a>,
    out: String,
    /// The window (s) and the tones in it.
    window: f64,
    tones: Vec<usize>,
}

impl Probe<'_, '_> {
    /// The tones with `rms` volts in all, from now on. The low ones are larger: the loop takes most of them away again.
    fn inject(&mut self, rms: f64) {
        let td = self.f.run.time();
        let n = self.tones.len();
        let top = self.tones[n - 1] as f64;
        let size: Vec<f64> = self.tones.iter().map(|k| (top / *k as f64).sqrt().min(6.0)).collect();
        let all = (size.iter().map(|s| 0.5 * s * s).sum::<f64>()).sqrt();
        // the phases of a sweep (Schroeder): the tones do not peak together
        let wave = self.tones.iter().enumerate().map(|(i, k)| Waveform::Sin { vo: 0.0, va: rms * size[i] / all, freq: *k as f64 / self.window, td, theta: 0.0, phase: -180.0 * (i * i) as f64 / n as f64 });
        self.f.run.set_source(SOURCE, Waveform::Sum(wave.collect()));
    }

    /// Waits, then measures one window: T at each tone.
    fn measure(&mut self, wait: f64) -> Result<Vec<C64>, SimError> {
        // in pieces: a run of thousands of periods with every signal kept would fill the memory
        const PIECES: usize = 16;
        for _ in 0..PIECES {
            self.f.advance(wait / PIECES as f64)?;
        }
        let from = self.f.run.time();
        let mut sums = vec![(C64::ZERO, C64::ZERO); self.tones.len()];
        for _ in 0..PIECES {
            let w: TranResult = self.f.advance(self.window / PIECES as f64)?;
            let get = |name: &str| w.signal(&format!("V({name})")).map(|s| s.values.as_slice()).ok_or_else(|| SimError::Invalid(format!("内部エラー: V({name}) が結果にありません")));
            let (x, y) = (get(&self.out)?, get(NODE)?);
            for (k, (sx, sy)) in self.tones.iter().zip(&mut sums) {
                let om = TAU * *k as f64 / self.window;
                correlate(&w.time, x, from, om, sx);
                correlate(&w.time, y, from, om, sy);
            }
        }
        Ok(sums.iter().map(|(x, y)| -*x / *y).collect())
    }
}

/// Lets the circuit come to rest, puts the signal in and measures the loop gain. `watch` stops it.
pub fn loop_gain_switching(c: &Circuit, s: &FraSettings, watch: Option<Arc<TranWatch>>) -> Result<Fra, SimError> {
    let bad = |m: String| SimError::Invalid(m);
    let part = s.part.trim();
    let e = c.elements.iter().find(|e| e.name().eq_ignore_ascii_case(part)).ok_or_else(|| bad(format!("信号を入れる部品「{part}」がありません。出力から帰還の点 (FB) へ行く抵抗を選んでください")))?;
    let Element::Resistor { name, a, b, .. } = e else { return Err(bad(format!("「{part}」は抵抗ではありません。出力から帰還の点 (FB) へ行く抵抗 (分圧の上側) を選んでください"))) };
    let (a, b) = (*a, *b);
    if a == b || a == 0 || b == 0 {
        return Err(bad(format!("「{name}」は、出力と帰還の点 (FB) の間の抵抗ではありません (分圧の上側の抵抗を選んでください)")));
    }
    let held = |n: usize| c.elements.iter().any(|e| matches!(e, Element::VSource { name, p, n: m, .. } if !name.contains('.') && (*p == n || *m == n)));
    let (out, fb) = match s.dir {
        BreakDirection::AToB => (a, b),
        BreakDirection::BToA => (b, a),
        // the side of the divider is the one with a resistor on to ground and no capacitor of the output on it
        BreakDirection::Auto => {
            if stores(c, b, Some(a)) && !stores(c, a, Some(b)) { (b, a) } else { (a, b) }
        }
    };
    if held(out) || held(fb) {
        return Err(bad(format!("「{name}」の端が電源につながっているので、ループを測れません。出力から帰還の点へ行く抵抗を選んでください")));
    }
    let probe_circuit = cut(c, name, out, fb);
    let mut f = Follower::new(&probe_circuit, &s.base, watch)?;
    let (r, w) = f.settle()?;
    if !r.settled {
        return Err(bad(format!("{} まで解いても落ち着かないので、ループを測れません (動いているのは {})。「落ち着くまで解いて測る」で確かめてください", crate::format_time(s.base.limit), r.drift_of)));
    }
    if !r.regular {
        return Err(bad("スイッチングの間隔がそろっていない (軽い負荷での間引き・バースト) ので、ループを測れません。負荷を重くしてください".into()));
    }
    let volts = w.signal(&format!("V({})", c.names[out])).map_or(0.0, |s| s.values.iter().sum::<f64>() / s.values.len().max(1) as f64);
    let mut warnings = vec![];
    // the window: whole switching periods, and one cycle of the lowest tone
    let (window, top) = if r.freq > 0.0 {
        let n = (r.freq / s.fmin.unwrap_or(r.freq / 200.0)).ceil().max(20.0);
        let limit = 0.45 * r.freq;
        if s.fmax.is_some_and(|x| x > limit) {
            warnings.push(format!("スイッチングの周波数 ({}Hz) の半分より上は測れないので、{}Hz までにしました", crate::format_value(r.freq), crate::format_value(limit)));
        }
        (n / r.freq, s.fmax.map_or(limit, |x| x.min(limit)))
    } else {
        let lo = s.fmin.ok_or_else(|| bad("スイッチングしない回路です。下の周波数を入れるか、ふつうのループゲインを使ってください".into()))?;
        (1.0 / lo, s.fmax.unwrap_or(1e3 * lo))
    };
    // twenty steps in a cycle of the highest one
    let fine = 1.0 / (20.0 * s.base.tstep);
    let top = if top > fine {
        warnings.push(format!("刻みが粗いので、{}Hz までにしました (刻みを細かくすると、上まで測れます)", crate::format_value(fine)));
        fine
    } else {
        top
    };
    let last = (top * window).floor() as usize;
    if last < 3 {
        return Err(bad("測る周波数の範囲が狭すぎます。下の周波数を下げるか、上の周波数を上げてください".into()));
    }
    let tones = tones(last, s.points.clamp(4, 80));
    let mut signal = s.level * volts.abs().max(0.1);
    let mut p = Probe { f: &mut f, out: c.names[out].clone(), window, tones: tones.clone() };
    let mut best: Option<(usize, Vec<C64>, Vec<f64>, f64)> = None;
    for round in 0..3 {
        // a loop that rings takes longer to forget the change of the signal
        let longer = f64::from(1 << round);
        p.inject(signal);
        let one = p.measure(longer * window)?;
        p.inject(0.5 * signal);
        let half = p.measure(0.5 * longer * window)?;
        let spread: Vec<f64> = one.iter().zip(&half).map(|(a, b)| (*a - *b).abs() / (1.0 + b.abs())).collect();
        let rough = spread.iter().filter(|s| !(**s <= SPREAD)).count();
        if best.as_ref().is_none_or(|b| rough < b.0) {
            // the smaller signal is the truer one
            best = Some((rough, half, spread, 0.5 * signal));
        }
        // (a few points on the peak of the output filter are not worth another round: they are left out)
        if 6 * rough <= tones.len() {
            break;
        }
        signal /= 2.0;
    }
    let solved = p.f.run.time();
    let (rough, t, spread, signal) = best.expect("one round at least");
    // a point that depends on the size of the signal is no loop gain: left out, and said
    let kept: Vec<usize> = (0..tones.len()).filter(|k| spread[*k] <= SPREAD).collect();
    if kept.len() < 4 {
        return Err(bad("入れた信号のとおりに出力が動かず、ループを測れません。ループが発振している (出力が、スイッチングとは別に揺れている) かもしれません。過渡解析で出力の波形を確かめてください".into()));
    }
    if rough > 0 {
        warnings.push(format!("{} 点のうち {rough} 点は、信号の大きさを変えると答えが {:.0} % より変わったので外しました。出力フィルタの共振の山か、ループが不安定に近い所です", tones.len(), 100.0 * SPREAD));
    }
    let t: Vec<C64> = kept.iter().map(|k| t[*k]).collect();
    if t.iter().map(|t| t.abs()).fold(0.0, f64::max) < 1.0 {
        warnings.push("この範囲ではループゲインが 1 を超えません。下の周波数を下げてみてください。それでも超えないなら、選んだ抵抗が帰還のループの途中にないか、出力側のネットが逆かもしれません".into());
    }
    Ok(Fra { freq: kept.iter().map(|k| tones[*k] as f64 / window).collect(), t, spread: kept.iter().map(|k| spread[*k]).collect(), left_out: rough, fsw: r.freq, volts, signal, solved, from_net: c.names[out].clone(), to_net: c.names[fb].clone(), element: name.clone(), warnings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ac::{AcSettings, AcSweep};

    /// Drive (gain -A of the feedback) -> Rp, Cp -> the output, buffered: the loop `A k / (1 + jw Rp Cp)` with nothing that switches.
    fn linear() -> Circuit {
        let mut c = Circuit::new();
        let (drv, mid, out, fb) = (c.node("DRV"), c.node("MID"), c.node("OUT"), c.node("FB"));
        c.elements.push(Element::Vcvs { name: "E1".into(), p: drv, n: 0, cp: 0, cn: fb, gain: 200.0 });
        c.elements.push(Element::Resistor { name: "RP".into(), a: drv, b: mid, r: 1000.0 });
        c.elements.push(Element::Capacitor { name: "CP".into(), a: mid, b: 0, c: 1e-6 });
        c.elements.push(Element::Vcvs { name: "E2".into(), p: out, n: 0, cp: mid, cn: 0, gain: 1.0 });
        c.elements.push(Element::Resistor { name: "R1".into(), a: out, b: fb, r: 9000.0 });
        c.elements.push(Element::Resistor { name: "R2".into(), a: fb, b: 0, r: 1000.0 });
        c.elements.push(Element::Capacitor { name: "CFF".into(), a: fb, b: out, c: 1e-9 });
        c.elements.push(Element::Resistor { name: "RL".into(), a: out, b: 0, r: 100.0 });
        c
    }

    #[test]
    fn on_a_linear_loop_the_injected_signal_gives_what_the_small_signal_analysis_does() {
        let c = linear();
        let s = FraSettings { base: SettleSettings { tstep: 1e-6, uic: false, limit: 5e-3, ..Default::default() }, part: "R1".into(), dir: BreakDirection::AToB, fmin: Some(100.0), fmax: Some(20e3), points: 12, ..Default::default() };
        let r = loop_gain_switching(&c, &s, None).unwrap();
        assert_eq!((r.from_net.as_str(), r.left_out, r.fsw), ("OUT", 0, 0.0));
        // the feed-forward capacitor is cut with the resistor: compared with the formula, which has it in the divider
        for (f, t) in r.freq.iter().zip(&r.t) {
            let w = TAU * f;
            let up = C64::new(1.0 / 9000.0, w * 1e-9) / C64::new(1.0 / 9000.0 + 1.0 / 1000.0, w * 1e-9);
            let want = up * C64::new(200.0, 0.0) / C64::new(1.0, w * 1e-3);
            assert!((*t - want).abs() < 0.01 * (1.0 + want.abs()), "{f} Hz: {t:?} {want:?}");
        }
        // with no such capacitor the small-signal analysis cuts the same loop
        let mut c = c;
        c.elements.retain(|e| e.name() != "CFF");
        let r = loop_gain_switching(&c, &s, None).unwrap();
        let ac = crate::loop_gain(&c, "R1", BreakDirection::AToB, &AcSettings { fstart: r.freq[3], fstop: r.freq[3] * 1.0001, sweep: AcSweep::Decade(1) }).unwrap();
        assert!((r.t[3] - ac.t[0]).abs() < 0.01 * ac.t[0].abs(), "{:?} {:?}", r.t[3], ac.t[0]);
    }

    #[test]
    fn the_tones_are_whole_numbers_and_the_divider_is_found() {
        assert_eq!(tones(10, 4), vec![1, 2, 5, 10]);
        assert_eq!(tones(3, 30), vec![1, 2, 3]);
        let mut c = linear();
        c.elements.push(Element::Capacitor { name: "CO".into(), a: 3, b: 0, c: 1e-6 });
        assert_eq!(cut_candidates(&c), vec!["R1".to_string()]);
        let s = |p: &str| FraSettings { part: p.into(), ..Default::default() };
        for (p, why) in [("R9", "ありません"), ("CP", "抵抗ではありません"), ("R2", "分圧の上側")] {
            assert!(loop_gain_switching(&c, &s(p), None).unwrap_err().to_string().contains(why));
        }
    }

    /// A buck at 100 kHz with a compensator that is only a gain: the loop is the averaged model's `Vin/Vramp * Kc * divider` through the
    /// output filter, which is what the textbooks give for voltage mode.
    #[test]
    fn a_switching_buck_gives_the_loop_of_the_averaged_model() {
        let mut c = Circuit::new();
        let (vin, sw, out, fb, reference, ea, ramp, gate, l) = (c.node("VIN"), c.node("SW"), c.node("OUT"), c.node("FB"), c.node("REF"), c.node("EA"), c.node("RAMP"), c.node("GATE"), c.node("LX"));
        let dc = |name: &str, p: usize, v: f64| Element::VSource { name: name.into(), p, n: 0, wave: Waveform::Dc(v), ac: None };
        c.elements.push(dc("V1", vin, 10.0));
        c.elements.push(dc("VR", reference, 1.0));
        c.elements.push(Element::VSource { name: "VS".into(), p: ramp, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: 1.0, td: 0.0, tr: 9.98e-6, tf: 1e-8, pw: 1e-8, per: 1e-5 }, ac: None });
        // duty = 0.5 + 0.2 (REF - FB): the bias keeps the loop where its gain is known
        let half = c.node("HALF");
        c.elements.push(dc("VH", half, 0.5));
        c.elements.push(Element::Vcvs { name: "EE".into(), p: ea, n: half, cp: reference, cn: fb, gain: 2.0 });
        c.elements.push(Element::Vcvs { name: "EG".into(), p: gate, n: 0, cp: ea, cn: ramp, gain: 1.0 });
        // half way over the switches are sqrt(ron roff) = 1 ohm: with a larger roff that resistance, met in every edge, damps the
        // filter's peak, which the averaged model does not have (8 % off there instead of 3 %)
        c.elements.push(Element::Switch { name: "S1".into(), a: vin, b: sw, cp: gate, cn: 0, model: crate::circuit::SwitchModel { ron: 0.01, roff: 100.0, vt: 0.0, vw: 0.02 } });
        c.elements.push(Element::Switch { name: "S2".into(), a: sw, b: 0, cp: 0, cn: gate, model: crate::circuit::SwitchModel { ron: 0.01, roff: 100.0, vt: 0.0, vw: 0.02 } });
        c.elements.push(Element::Resistor { name: "RD".into(), a: sw, b: l, r: 0.09 });
        c.elements.push(Element::Inductor { name: "L1".into(), a: l, b: out, l: 47e-6 });
        let cap = c.node("CX");
        c.elements.push(Element::Resistor { name: "RC".into(), a: out, b: cap, r: 0.2 });
        c.elements.push(Element::Capacitor { name: "C1".into(), a: cap, b: 0, c: 100e-6 });
        c.elements.push(Element::Resistor { name: "RL".into(), a: out, b: 0, r: 5.0 });
        c.elements.push(Element::Resistor { name: "R1".into(), a: out, b: fb, r: 4000.0 });
        c.elements.push(Element::Resistor { name: "R2".into(), a: fb, b: 0, r: 1000.0 });
        let s = FraSettings { base: SettleSettings { tstep: 1e-7, uic: false, limit: 20e-3, loads: vec!["RL".into()], ..Default::default() }, part: "R1".into(), fmin: Some(1e3), points: 9, level: 0.02, ..Default::default() };
        let r = loop_gain_switching(&c, &s, None).unwrap();
        assert!((r.fsw - 1e5).abs() < 1.0 && r.left_out == 0, "{} {} {:?} {:?} {:?} {}", r.fsw, r.left_out, r.freq, r.db(), r.spread, r.solved);
        let one = C64::new(1.0, 0.0);
        for (f, t) in r.freq.iter().zip(&r.t).filter(|(f, _)| **f < 2e4) {
            let w = TAU * f;
            let zc = C64::new(0.2, -1.0 / (w * 100e-6));
            let zo = one / (one / zc + C64::new(1.0 / 5.0 + 1.0 / 5000.0, 0.0));
            let want = zo / (zo + C64::new(0.1, w * 47e-6)) * C64::new(10.0 * 2.0 * 0.2, 0.0);
            assert!((*t - want).abs() < 0.08 * (0.3 + want.abs()), "{f} Hz: {t:?} {want:?}");
        }
    }
}
