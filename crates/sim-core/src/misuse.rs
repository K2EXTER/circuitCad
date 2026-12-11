//! Mistakes of the user, not faults of the parts (candidate V14): the supply connected the wrong way round, a supply too high for the
//! input (12 V into a 5 V board), and an output shorted to ground at its connector. Each is put into the circuit, the DC operating point
//! is solved and the part ratings are checked (`check_ratings`, plus each IC's supply pins against its maximum supply voltage), and
//! what was not already over when healthy is reported, as the fault simulation does (`assess_safety`). A circuit with a fuse also gets
//! a transient run from power-on: when the fuse blows, the state after it (the fuse open) is what is checked, and the report says the
//! protection worked and when.

use crate::circuit::{Circuit, Element};
use crate::dc::{dc_op, DcResult};
use crate::fault::Danger;
use crate::ratings::{RatingIssue, RatingLevel};
use crate::waveform::Waveform;
use sch_core::{extract, Kind, PinKind, Schematic};

/// The short at a connector (Ω): a wire or a screwdriver.
pub const SHORT_OHMS: f64 = 0.01;
/// A pin below this (V) is driven the wrong way round: most ICs allow −0.3 V (their absolute maximum ratings).
const REVERSE_V: f64 = -0.5;
/// The common supply voltages: a supply "too high" is the next one above it.
const COMMON_VOLTS: [f64; 7] = [3.3, 5.0, 9.0, 12.0, 15.0, 24.0, 48.0];

/// One mistake.
#[derive(Clone, Debug, PartialEq)]
pub enum Misuse {
    /// The supply (a voltage source's refdes) connected the wrong way round.
    Reverse(String),
    /// The supply raised to this voltage (V).
    Over(String, f64),
    /// This net shorted to ground (Ω `SHORT_OHMS`).
    Short(String),
}

impl Misuse {
    /// "V1 を逆につなぐ", "V1 に 12 V をつなぐ", "OUT を GND にショート".
    pub fn title(&self) -> String {
        match self {
            Misuse::Reverse(s) => format!("{s} を逆につなぐ"),
            Misuse::Over(s, v) => format!("{s} に {} V をつなぐ", crate::format_value(*v)),
            Misuse::Short(n) => format!("{n} を GND にショート"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MisuseSettings {
    /// The resistance of the source and its wiring (Ω), for the run of a circuit with a fuse.
    pub r_source: f64,
    /// How long the run of a circuit with a fuse watches (s).
    pub tstop: f64,
}

impl Default for MisuseSettings {
    fn default() -> Self {
        Self { r_source: 0.1, tstop: 1.0 }
    }
}

/// A fuse that blew, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Blown {
    pub fuse: String,
    pub at: f64,
}

/// What one mistake does.
#[derive(Clone, Debug)]
pub struct MisuseReport {
    pub misuse: Misuse,
    pub level: Danger,
    /// New or worse findings than when healthy, worst first.
    pub issues: Vec<RatingIssue>,
    /// The mistaken circuit has no DC state (a large current).
    pub unsolvable: bool,
    /// The fuses that blew in the run from power-on: what is checked is the state after them.
    pub blown: Vec<Blown>,
    /// The current the supplies give (A), healthy and with the mistake (after the fuses).
    pub supply_before: f64,
    pub supply_after: Option<f64>,
    /// What to add, in words.
    pub advice: Vec<String>,
}

/// The supplies of the sheet: (refdes, DC volts) of the voltage sources whose − is ground (as `inrush` finds them).
pub fn supplies(sch: &Schematic, c: &Circuit) -> Vec<(String, f64)> {
    crate::inrush::supplies(&sch.flat(), c)
}

/// The next common supply voltage above `v` (twice `v` above 48 V).
pub fn next_voltage(v: f64) -> f64 {
    COMMON_VOLTS.iter().copied().find(|x| *x > v.abs() * 1.05).unwrap_or(v.abs() * 2.0)
}

/// The nets an output may be shorted at: those that reach a connector, other than ground and the supplies.
pub fn connector_nets(sch: &Schematic, c: &Circuit) -> Vec<String> {
    let flat = sch.flat();
    let supply_nets: Vec<String> = supply_nets(&flat, c);
    extract(&flat)
        .into_iter()
        .filter(|n| n.name != "GND" && !supply_nets.contains(&n.name))
        .filter(|n| n.pins.iter().any(|p| flat.components.iter().any(|x| x.refdes == p.refdes && is_connector(&x.kind, &x.refdes))))
        .map(|n| n.name)
        .collect()
}

/// The usual mistakes of a sheet: each supply the wrong way round and at the next common voltage, each connector's signal shorted.
pub fn usual_misuses(sch: &Schematic, c: &Circuit) -> Vec<Misuse> {
    let mut out = vec![];
    for (s, v) in supplies(sch, c) {
        out.push(Misuse::Reverse(s.clone()));
        out.push(Misuse::Over(s, next_voltage(v)));
    }
    out.extend(connector_nets(sch, c).into_iter().map(Misuse::Short));
    out
}

fn is_connector(kind: &Kind, refdes: &str) -> bool {
    let head: String = refdes.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_uppercase();
    matches!(kind, Kind::Header(_)) || (matches!(kind, Kind::Custom) && matches!(head.as_str(), "J" | "P" | "CN" | "CON" | "TB"))
}

/// The nets the supplies drive (their + side), and those named by a power symbol.
fn supply_nets(flat: &Schematic, c: &Circuit) -> Vec<String> {
    let nets = extract(flat);
    let mut out: Vec<String> = flat.components.iter().filter(|x| x.kind == Kind::Power).map(|x| x.value.clone()).collect();
    for (s, _) in crate::inrush::supplies(flat, c) {
        if let Some(n) = nets.iter().find(|n| n.pins.iter().any(|p| p.refdes == s && p.pin == "+")) {
            out.push(n.name.clone());
        }
    }
    out
}

/// `c` with the mistake in it (the supplies at their DC values: the state it settles at).
fn mistaken(c: &Circuit, m: &Misuse) -> Option<Circuit> {
    let mut out = c.clone();
    match m {
        Misuse::Reverse(s) | Misuse::Over(s, _) => {
            let wave = out.elements.iter_mut().find_map(|e| match e {
                Element::VSource { name, wave, .. } if name == s => Some(wave),
                _ => None,
            })?;
            let Waveform::Dc(v) = *wave else { return None };
            *wave = Waveform::Dc(match m {
                Misuse::Over(_, to) => *to,
                _ => -v,
            });
        }
        Misuse::Short(net) => {
            let a = out.find_node(net)?;
            out.add(Element::Resistor { name: "MISUSE.short".into(), a, b: 0, r: SHORT_OHMS });
        }
    }
    Some(out)
}

/// The fuses of the sheet: the library parts whose model is a fuse (`FUSE_1A`).
fn fuses(flat: &Schematic) -> Vec<String> {
    flat.components
        .iter()
        .filter(|x| x.custom.as_ref().and_then(|s| s.sim.as_ref()).is_some_and(|m| m.name.to_ascii_uppercase().contains("FUSE")))
        .map(|x| x.refdes.clone())
        .collect()
}

/// `c` with the fuse open (its resistance made huge).
fn fuse_open(c: &Circuit, fuse: &str) -> Circuit {
    let mut out = c.clone();
    for e in out.elements.iter_mut() {
        if let Element::Resistor { name, r, .. } = e
            && name == &format!("{fuse}.Rf")
        {
            *r = 1e12;
        }
    }
    out
}

/// `c` with the fuses whole: the model's heat source taken out, so the DC point cannot settle on its other state (blown, the latch
/// holding the heat up), which it may pick at no current.
fn fuses_whole(c: &Circuit, fuses: &[String]) -> Circuit {
    let mut out = c.clone();
    out.elements.retain(|e| !fuses.iter().any(|f| e.name() == format!("{f}.Bq")));
    out
}

/// The current all the supplies give (A).
fn supply_current(dc: &DcResult, list: &[(String, f64)]) -> f64 {
    list.iter().filter_map(|(s, _)| dc.element(s)).map(|e| e.current.abs()).sum()
}

/// Whether an IC's pin takes its supply: `Some(true)` the positive one (VCC, VDD, V+, VIN, a regulator's IN, or a pin marked as a
/// supply input), `Some(false)` ground (GND, VSS, V−, VEE), `None` any other pin.
pub(crate) fn supply_pin(p: &sch_core::SymPin) -> Option<bool> {
    let name = p.name.to_ascii_uppercase();
    if ["GND", "VSS", "V-", "VEE"].iter().any(|n| name == *n) || name.contains("GND") {
        return Some(false);
    }
    let vcc = match p.kind {
        Some(k) => k == PinKind::PowerIn,
        // (a regulator's input is often just "IN")
        None => ["VCC", "VDD", "V+", "VIN"].iter().any(|n| name.starts_with(n)) || name == "IN",
    };
    vcc.then_some(true)
}

/// Each IC's supply against its largest supply voltage (`v_max` of a part that is not a transistor), and a supply pin driven below
/// ground: what `check_ratings` does not see.
pub fn supply_pin_issues(flat: &Schematic, dc: &DcResult) -> Vec<RatingIssue> {
    let nets = extract(flat);
    let net_of = |r: &str, pin: &str| nets.iter().find(|n| n.pins.iter().any(|p| p.refdes == r && p.pin == pin)).map(|n| n.name.clone());
    let mut out = vec![];
    for c in flat.components.iter().filter(|c| c.kind == Kind::Custom) {
        let Some(sym) = &c.custom else { continue };
        // a transistor's v_max is its Vce / Vds: `check_ratings` takes it
        let element = sym.sim.as_ref().map(|m| m.element.to_ascii_uppercase()).unwrap_or_default();
        if matches!(element.as_str(), "Q" | "M" | "J" | "D") {
            continue;
        }
        let (mut vcc, mut gnd) = (vec![], vec![]);
        for p in &sym.pins {
            let role = supply_pin(p);
            let (is_gnd, is_vcc) = (role == Some(false), role == Some(true));
            let Some(v) = net_of(&c.refdes, &p.number).and_then(|n| if n == "GND" { Some(0.0) } else { dc.voltage(&n) }) else { continue };
            if is_gnd {
                gnd.push(v);
            } else if is_vcc {
                vcc.push((p.name.clone(), v));
            }
        }
        let ground = gnd.iter().copied().fold(f64::INFINITY, f64::min);
        let ground = if ground.is_finite() { ground } else { 0.0 };
        let vmax = sym.ratings.as_ref().and_then(|r| r.v_max);
        for (pin, v) in vcc {
            let v = v - ground;
            if v < REVERSE_V {
                out.push(RatingIssue {
                    refdes: c.refdes.clone(),
                    level: RatingLevel::Over,
                    message: format!("{} の {pin} に、逆向きに {:.1} V かかっています (多くの IC は −0.3 V まで)", c.refdes, -v),
                    hint: "電源の入口に、逆接続の保護 (直列のショットキーダイオードか P チャネル MOSFET) を入れます。".into(),
                });
            } else if let Some(vmax) = vmax.filter(|m| *m > 0.0 && v > *m) {
                out.push(RatingIssue {
                    refdes: c.refdes.clone(),
                    level: RatingLevel::Over,
                    message: format!("{} の {pin} に {:.1} V かかっています。最大 {} V を超えています", c.refdes, v, crate::format_value(vmax)),
                    hint: "入口に、電圧を抑える部品 (ツェナーダイオードか TVS と、その前の抵抗かヒューズ) を入れるか、入力の電圧の範囲が広い部品を選びます。".into(),
                });
            }
        }
    }
    out
}

/// All the rating findings of a state.
fn findings(flat: &Schematic, dc: &DcResult) -> Vec<RatingIssue> {
    let mut v = crate::check_ratings(flat, dc);
    v.extend(supply_pin_issues(flat, dc));
    v
}

/// What the mistake `m` does to the circuit `c` of `sch`.
pub fn check_misuse(sch: &Schematic, c: &Circuit, m: &Misuse, s: &MisuseSettings) -> Result<MisuseReport, String> {
    let flat = sch.flat();
    let list = crate::inrush::supplies(&flat, c);
    let fuse_list = fuses(&flat);
    let healthy = dc_op(&fuses_whole(c, &fuse_list)).map_err(|e| format!("DC動作点を解けませんでした (誤りを入れる前の回路): {e}"))?;
    let wrong = mistaken(c, m).ok_or_else(|| format!("「{}」を回路に入れられません (その電源・ネットがありません)", m.title()))?;
    // a fuse in the circuit: does it blow, from power-on with the mistake in? (the DC point is solved with the fuses that did not
    // blow held whole, and those that blew open)
    let mut blown = vec![];
    let mut settled = wrong.clone();
    if !fuse_list.is_empty() {
        let targets: Vec<(String, f64)> = list
            .iter()
            .map(|(n, v)| {
                let to = match m {
                    Misuse::Reverse(x) if x == n => -v,
                    Misuse::Over(x, to) if x == n => *to,
                    _ => *v,
                };
                (n.clone(), to)
            })
            .collect();
        let on = crate::inrush::switched_on(&wrong, &targets, s.r_source);
        let tr = crate::transient(&on, &crate::TranSettings { tstop: s.tstop, tstep: crate::auto_tstep(s.tstop), uic: true }).map_err(|e| format!("電源投入の過渡解析ができませんでした: {e}"))?;
        for f in &fuse_list {
            // the fuse model's heat (`x`): it opens at 0.95 and stays open (`FUSE_1A`)
            let Some(heat) = tr.signal(&format!("V({f}.x)")) else { continue };
            if heat.values.last().is_some_and(|x| *x >= 0.9) {
                let k = heat.values.iter().position(|x| *x >= 0.95).unwrap_or(heat.values.len() - 1);
                blown.push(Blown { fuse: f.clone(), at: tr.time[k] });
                settled = fuse_open(&settled, f);
            }
        }
    }
    let before = findings(&flat, &healthy);
    let worst_before = |refdes: &str| before.iter().filter(|i| i.refdes == refdes).map(|i| i.level).max();
    let supply_before = supply_current(&healthy, &list);
    let whole: Vec<String> = fuse_list.iter().filter(|f| !blown.iter().any(|b| &b.fuse == *f)).cloned().collect();
    let (issues, unsolvable, supply_after) = match dc_op(&fuses_whole(&settled, &whole)) {
        Ok(dc) => {
            let mut v: Vec<RatingIssue> = findings(&flat, &dc).into_iter().filter(|i| worst_before(&i.refdes).is_none_or(|l| i.level > l)).collect();
            v.sort_by_key(|i| std::cmp::Reverse(i.level));
            (v, false, Some(supply_current(&dc, &list)))
        }
        Err(_) => (vec![], true, None),
    };
    let level = if unsolvable {
        Danger::Danger
    } else {
        match issues.first().map(|i| i.level) {
            Some(RatingLevel::Over) => Danger::Danger,
            Some(RatingLevel::Caution) => Danger::Caution,
            None => Danger::Safe,
        }
    };
    let advice = if level == Danger::Safe { vec![] } else { advice(m, !fuse_list.is_empty()) };
    Ok(MisuseReport { misuse: m.clone(), level, issues, unsolvable, blown, supply_before, supply_after, advice })
}

/// What protects against the mistake.
fn advice(m: &Misuse, has_fuse: bool) -> Vec<String> {
    let mut out = match m {
        Misuse::Reverse(_) => vec![
            "電源の入口に直列のショットキーダイオード (1N5819 など) を入れると、逆につないでも電流が流れません。電圧が 0.3〜0.4 V 下がります".to_string(),
            "電圧を下げたくないときは、P チャネル MOSFET (AO3401A など) の逆接続保護にします (サンプル「逆接続の保護」)".to_string(),
        ],
        Misuse::Over(..) => vec![
            "入口に、決まった電圧で電流を逃がすツェナーダイオードか TVS を入れ、その前に抵抗かヒューズを入れて、逃がす電流を制限します".to_string(),
            "レギュレータの入力の最大電圧が大きい部品 (7805 は 35 V まで) を入口に置くと、高い電源でも中の IC は守られます".to_string(),
        ],
        Misuse::Short(_) => vec!["コネクタに出る線に直列の抵抗 (100〜470 Ω) を入れると、ショートしても電流が制限されます".to_string()],
    };
    if !has_fuse {
        out.push("電源の入口にヒューズを入れると、誤りで大きな電流が流れたときに切れて、ほかの部品を守ります (レッスン「保護回路」)".to_string());
    }
    out
}

impl MisuseReport {
    /// Plain Japanese: the verdict, the fuses that blew, the parts at risk.
    pub fn summary(&self) -> Vec<String> {
        let mut out = vec![];
        out.push(match (self.level, self.unsolvable) {
            (_, true) => "危険: 状態が定まりません。実機では大きな電流が流れ、部品が壊れるおそれがあります".to_string(),
            (Danger::Safe, _) => "安全: 定格を超える部品は新しく出ません".to_string(),
            (Danger::Caution, _) => "注意: 余裕がなくなる部品があります".to_string(),
            (Danger::Danger, _) => "危険: 定格を超える部品があり、壊れるおそれがあります".to_string(),
        });
        for b in &self.blown {
            out.push(format!("{} が {}s で切れて、回路を守りました", b.fuse, crate::format_value(b.at)));
        }
        if let Some(a) = self.supply_after {
            out.push(format!("電源の電流: {}A → {}A", crate::format_value(self.supply_before), crate::format_value(a)));
        }
        for i in self.issues.iter().take(5) {
            out.push(format!("・{}", i.message));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(name: &str) -> Schematic {
        let p = format!("{}/../../docs/examples/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
    }

    #[test]
    fn the_next_supply_voltage() {
        assert_eq!(next_voltage(3.3), 5.0);
        assert_eq!(next_voltage(5.0), 9.0);
        assert_eq!(next_voltage(12.0), 15.0);
        assert_eq!(next_voltage(60.0), 120.0);
    }

    /// The sample of V14: every usual mistake leaves it safe, its input shorted blows the fuse within a millisecond; without the
    /// reverse-protection diode (shorted) the reversed supply is no longer safe.
    #[test]
    fn the_protected_sample_survives_the_usual_mistakes() {
        let s = example("misuse_protection.schjson");
        let c = crate::from_schematic(&s).unwrap();
        let usual = usual_misuses(&s, &c);
        assert_eq!(usual, vec![Misuse::Reverse("V1".into()), Misuse::Over("V1".into(), 15.0), Misuse::Short("OUT".into())]);
        let set = MisuseSettings::default();
        for m in &usual {
            let r = check_misuse(&s, &c, m, &set).unwrap();
            assert_eq!(r.level, Danger::Safe, "{}: {:?}", m.title(), r.issues);
            assert!(r.blown.is_empty(), "{}: {:?}", m.title(), r.blown);
        }
        // healthy, it draws the LED's 3 mA and the regulator's own 3.2 mA
        let r = check_misuse(&s, &c, &Misuse::Short("VIN".into()), &set).unwrap();
        assert!((r.supply_before - 6.3e-3).abs() < 0.5e-3, "{}", r.supply_before);
        assert_eq!(r.blown.len(), 1);
        assert!(r.blown[0].at < 1e-3, "{:?}", r.blown);
        assert!(r.supply_after.unwrap() < 1e-6);
        // the diode taken out (shorted): the reversed 12 V reaches the regulator and the capacitor
        let bare = crate::with_fault(&c, "D1", crate::Fault::Short).unwrap();
        let r = check_misuse(&s, &bare, &Misuse::Reverse("V1".into()), &set).unwrap();
        assert_eq!(r.level, Danger::Danger, "{:?}", r.summary());
        assert!(r.issues.iter().any(|i| i.refdes == "U1" && i.message.contains("逆向き")), "{:?}", r.summary());
        assert!(!r.advice.is_empty());
    }

    /// The sample of the reverse protection: the diode and the P-channel MOSFET keep the LEDs safe when the 9 V is reversed.
    #[test]
    fn a_protected_input_is_safe_reversed() {
        let s = example("reverse_protection.schjson");
        let c = crate::from_schematic(&s).unwrap();
        assert_eq!(supplies(&s, &c), vec![("V1".to_string(), 9.0)]);
        let r = check_misuse(&s, &c, &Misuse::Reverse("V1".into()), &MisuseSettings::default()).unwrap();
        assert!(!r.unsolvable);
        assert!(r.issues.iter().all(|i| !i.refdes.starts_with('D') || i.level != RatingLevel::Over), "{:?}", r.issues);
    }
}
