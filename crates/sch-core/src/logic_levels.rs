//! Logic levels on both ends of a net (AA14), part of the design review: a driver whose High is below what the receiver takes as
//! High (3.3 V into a 74HC on 5 V), a driver above what the receiver's pin stands (5 V into a part on 3.3 V), an I²C pull-up too
//! weak or too strong for the bus, and a resistor or an LED that takes more current than an output may give.
//!
//! The levels come from the makers' data sheets (`logic_levels.json`, by part name); a part not in the table is left alone. A
//! net's voltage is read from the drawing only (a DC source, a supply's name such as 3V3, a fixed regulator's or a board's
//! supply pin); where it is not known, nothing is said.

use crate::netlist::{Problem, Severity};
use crate::review::{role, si_value, Ctx};
use crate::{Component, Kind, PinKind};
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::OnceLock;

/// The logic pins of a family of parts. `vih` / `vil` are shares of the supply, `vih_v` / `vil_v` volts.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogicFamily {
    /// Part names; a `*` at the end stands for anything.
    pub parts: Vec<String>,
    /// The names of the pins that feed the logic, or the board's own fixed supply (V).
    #[serde(default)]
    pub supply: Vec<String>,
    #[serde(default)]
    pub volts: Option<f64>,
    /// The pins these figures hold for (all but the supply pins when empty).
    #[serde(default)]
    pub pins: Vec<String>,
    #[serde(default)]
    pub open_drain: Vec<String>,
    /// Pull-ups inside the module on its open-drain pins (Ω).
    #[serde(default)]
    pub pull_up: Option<f64>,
    #[serde(default)]
    pub vih: Option<f64>,
    #[serde(default)]
    pub vil: Option<f64>,
    #[serde(default)]
    pub vih_v: Option<f64>,
    #[serde(default)]
    pub vil_v: Option<f64>,
    /// The highest input voltage: this much above the supply, or a fixed one whatever the supply.
    #[serde(default)]
    pub over: Option<f64>,
    #[serde(default)]
    pub max_v: Option<f64>,
    /// The current one output pin may give (A).
    #[serde(default)]
    pub i_max: Option<f64>,
    pub source: String,
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(p) => name.get(..p.len()).is_some_and(|n| n.eq_ignore_ascii_case(p)),
        None => name.eq_ignore_ascii_case(pattern),
    }
}

fn families() -> &'static [LogicFamily] {
    static T: OnceLock<Vec<LogicFamily>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("logic_levels.json")).expect("logic_levels.json"))
}

/// The figures of one pin of a part, when the table has them.
pub fn family(part: &str, pin: &str) -> Option<&'static LogicFamily> {
    families().iter().find(|f| f.parts.iter().any(|p| matches(p, part)) && (f.pins.is_empty() || f.pins.iter().any(|p| matches(p, pin))))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    In,
    Out,
    /// An input or an output by turns (a microcontroller's pin, a bus transceiver's).
    Both,
    /// Pulls low only.
    Drain,
}

/// A logic pin on a net: its part, its name, its figures and its supply's voltage.
struct End<'a> {
    c: &'a Component,
    pin: &'a str,
    fam: &'static LogicFamily,
    dir: Dir,
    vcc: f64,
}

impl End<'_> {
    fn name(&self) -> String {
        format!("{} の {}", self.c.refdes, self.pin)
    }
    fn takes(&self) -> bool {
        self.dir != Dir::Out
    }
    fn vih(&self) -> f64 {
        self.fam.vih_v.unwrap_or_else(|| self.fam.vih.unwrap_or(0.7) * self.vcc)
    }
    fn max_in(&self) -> f64 {
        self.fam.max_v.unwrap_or(self.vcc + self.fam.over.unwrap_or(0.5))
    }
}

/// The voltage in a supply's name: "3V3", "+5V", "VCC_3.3V", "5V0". None when the name has none, or a sign that makes it negative.
pub fn volts_in_name(name: &str) -> Option<f64> {
    let b = name.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
            i += 1;
        }
        if i < b.len() && matches!(b[i], b'V' | b'v') && !(start > 0 && (b[start - 1] == b'-' || b[start - 1].is_ascii_alphabetic())) {
            let whole: f64 = name[start..i].parse().ok()?;
            let rest = &b[i + 1..];
            let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            // what follows the figure must end the word (5VTOL is no supply)
            if rest.get(digits).is_some_and(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            let part = if digits > 0 && !name[start..i].contains('.') { name[i + 1..i + 1 + digits].parse::<f64>().ok()? / 10f64.powi(digits as i32) } else { 0.0 };
            return Some(whole + part);
        }
    }
    None
}

/// The highest voltage a source reaches, and whether it is a plain DC value: a DC value, or the larger level of a pulse.
fn source_high(value: &str) -> Option<(f64, bool)> {
    let up = value.trim().to_ascii_uppercase();
    if let Some(x) = up.strip_prefix("PULSE") {
        let words: Vec<f64> = x.split([' ', ',', '(', ')']).filter(|w| !w.is_empty()).take(2).filter_map(si_value).collect();
        let [a, b] = words[..] else { return None };
        return Some((a.max(b), false));
    }
    let first = up.trim_start_matches("DC ").split_whitespace().next()?;
    first.starts_with(|c: char| c.is_ascii_digit()).then(|| si_value(first)).flatten().map(|v| (v, true))
}

/// The DC voltage a net is held at, as far as the drawing says it.
fn supply_volts(x: &Ctx, n: usize) -> Option<f64> {
    if Some(n) == x.gnd {
        return Some(0.0);
    }
    for p in &x.nets[n].pins {
        let Some(&c) = x.comp.get(p.refdes.as_str()) else { continue };
        if c.kind == Kind::VSource
            && p.pin == "+"
            && x.net(&c.refdes, "-") == x.gnd
            && let Some((v, true)) = source_high(&c.value)
        {
            return Some(v);
        }
        // a board's supply pin (3V3, 5V) and a fixed regulator's output (its data's 出力電圧)
        if let Some((name, kind)) = x.lib_pin(&p.refdes, &p.pin) {
            if kind == Some(PinKind::PowerOut)
                && let Some(v) = volts_in_name(name)
            {
                return Some(v);
            }
            if matches!(name.to_ascii_uppercase().as_str(), "OUT" | "VOUT" | "VO")
                && let Some(row) = c.custom.as_ref().and_then(|s| s.ratings.as_ref()).and_then(|r| r.rows.iter().find(|r| r.name == "出力電圧"))
                && !row.value.contains(['〜', '～', '~'])
                && let Some(v) = si_value(&row.value)
            {
                return Some(v);
            }
        }
    }
    volts_in_name(&x.nets[n].name)
}

/// The pin numbers the digital cells of a part's model drive and read, for the parts whose pins carry no kind.
fn model_pins(c: &Component) -> (HashSet<&str>, HashSet<&str>) {
    let (mut outs, mut ins) = (HashSet::new(), HashSet::new());
    let Some(m) = c.custom.as_ref().and_then(|s| s.sim.as_ref()) else { return (outs, ins) };
    let Some(ports) = m.text.lines().find(|l| l.trim_start().to_ascii_lowercase().starts_with(".subckt")).map(|l| l.split_whitespace().skip(2).collect::<Vec<_>>()) else { return (outs, ins) };
    let pin_of = |port: &str| ports.iter().position(|p| p.eq_ignore_ascii_case(port)).and_then(|i| m.pins.get(i)).map(String::as_str);
    for l in m.text.lines().filter(|l| l.starts_with(['Y', 'y', 'S', 's'])) {
        let w: Vec<&str> = l.split_whitespace().collect();
        if l.starts_with(['S', 's']) {
            // the older models, gates of switches: Sname a b control+ control- model
            outs.extend(w.iter().skip(1).take(2).filter_map(|p| pin_of(p)));
            ins.extend(w.iter().skip(3).take(2).filter_map(|p| pin_of(p)));
            continue;
        }
        // Yname kind out outb vss vcc rout vt vh setlow resetlow [key=value ..] inputs
        outs.extend(w.iter().skip(2).take(2).filter_map(|p| pin_of(p)));
        for p in w.iter().skip(11) {
            let port = p.strip_prefix("oe=").unwrap_or(p);
            if !port.contains('=') {
                ins.extend(pin_of(port));
            }
        }
    }
    (outs, ins)
}

/// The logic pins on net `n` whose figures and supply are known.
fn logic_ends<'a>(x: &Ctx<'a>, n: usize) -> Vec<End<'a>> {
    let mut out: Vec<End> = vec![];
    for p in &x.nets[n].pins {
        let Some(&c) = x.comp.get(p.refdes.as_str()) else { continue };
        let (Some(sym), Some((name, kind))) = (c.custom.as_ref(), x.lib_pin(&p.refdes, &p.pin)) else { continue };
        let Some(fam) = family(&sym.name, name) else { continue };
        if fam.supply.iter().any(|s| s.eq_ignore_ascii_case(name)) || out.iter().any(|e| e.c.refdes == c.refdes && e.pin == name) {
            continue;
        }
        let dir = if fam.open_drain.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            Dir::Drain
        } else {
            match kind {
                Some(PinKind::Input) => Dir::In,
                Some(PinKind::Output) => Dir::Out,
                Some(PinKind::Bidir) => Dir::Both,
                Some(PinKind::OpenDrain) => Dir::Drain,
                Some(_) => continue,
                None => {
                    let (outs, ins) = model_pins(c);
                    match (outs.contains(p.pin.as_str()), ins.contains(p.pin.as_str())) {
                        (true, true) => Dir::Both,
                        (true, false) => Dir::Out,
                        (false, true) => Dir::In,
                        // a microcontroller without a model: its pins are named in the table
                        (false, false) if !fam.pins.is_empty() => Dir::Both,
                        (false, false) => continue,
                    }
                }
            }
        };
        let fed = |s: &&String| sym.pins.iter().filter(|q| s.eq_ignore_ascii_case(&q.name)).find_map(|q| supply_volts(x, x.net(&c.refdes, &q.number)?));
        let Some(vcc) = fam.volts.or_else(|| fam.supply.iter().find_map(|s| fed(&s))).filter(|v| *v > 0.5) else { continue };
        out.push(End { c, pin: name, fam, dir, vcc });
    }
    out
}

/// What holds a net high: its voltage and what it is, in words.
struct High {
    volts: f64,
    what: String,
    /// The part that does it (it is not held against its own pins).
    refdes: String,
    /// It may also be an input (a microcontroller's pin).
    maybe: bool,
}

/// The resistors from net `n` to a net of a known voltage above GND: (part, Ω, volts).
fn pull_ups<'a>(x: &Ctx<'a>, n: usize) -> Vec<(&'a Component, f64, f64)> {
    x.nets[n]
        .pins
        .iter()
        .filter_map(|p| x.comp.get(p.refdes.as_str()).copied())
        .filter(|c| role(c) == Some('R'))
        .filter_map(|c| {
            let (a, b) = x.ends(c)?;
            let other = if a == n { b } else { a };
            let v = supply_volts(x, other).filter(|v| *v > 0.5 && other != n)?;
            Some((c, si_value(&c.value).filter(|r| *r > 0.0)?, v))
        })
        .collect()
}

fn volts(v: f64) -> String {
    format!("{} V", (v * 100.0).round() / 100.0)
}

fn ohms(r: f64) -> String {
    let (v, u) = if r >= 1e3 { (r / 1e3, "kΩ") } else { (r, "Ω") };
    format!("{}{u}", (v * 100.0).round() / 100.0)
}

/// What one device's pin and a hand-sized bus of wiring add to an I²C line (F).
const PIN_F: f64 = 10e-12;
const WIRE_F: f64 = 20e-12;

pub(crate) fn logic_problems(x: &Ctx) -> Vec<Problem> {
    let mut out = vec![];
    for n in 0..x.nets.len() {
        if Some(n) == x.gnd {
            continue;
        }
        let ends = logic_ends(x, n);
        if ends.is_empty() {
            continue;
        }
        let pulls = pull_ups(x, n);
        // on an open-drain bus every part only pulls low: the pull-ups make the High
        let bus = ends.iter().any(|e| e.dir == Dir::Drain);
        let mut highs: Vec<High> = vec![];
        if !bus {
            highs.extend(ends.iter().filter(|e| matches!(e.dir, Dir::Out | Dir::Both)).map(|e| High {
                volts: e.vcc,
                what: format!("{} (電源 {})", e.name(), volts(e.vcc)),
                refdes: e.c.refdes.clone(),
                maybe: e.dir == Dir::Both,
            }));
        }
        let driven = highs.iter().any(|h| !h.maybe);
        if !driven {
            highs.extend(pulls.iter().map(|(c, _, v)| High { volts: *v, what: format!("プルアップ {} ({})", c.refdes, volts(*v)), refdes: c.refdes.clone(), maybe: false }));
            highs.extend(ends.iter().filter(|e| e.dir == Dir::Drain && e.fam.pull_up.is_some()).map(|e| High {
                volts: e.vcc,
                what: format!("{} の中のプルアップ ({})", e.c.refdes, volts(e.vcc)),
                refdes: e.c.refdes.clone(),
                maybe: false,
            }));
        }
        for p in x.nets[n].pins.iter().filter(|p| p.pin == "+") {
            if let Some(c) = x.comp.get(p.refdes.as_str()).filter(|c| c.kind == Kind::VSource)
                && x.net(&c.refdes, "-") == x.gnd
                && let Some((v, _)) = source_high(&c.value)
            {
                highs.push(High { volts: v, what: format!("{} ({})", c.refdes, volts(v)), refdes: c.refdes.clone(), maybe: false });
            }
        }
        for e in ends.iter().filter(|e| e.takes()) {
            out.extend(level_problem(x, e, &highs, driven));
        }
        if bus {
            out.extend(bus_pull_up(x, n, &ends, &pulls));
        }
        out.extend(too_much_current(x, n, &ends));
    }
    out
}

/// One input against everything that holds its net high.
fn level_problem(x: &Ctx, e: &End, highs: &[High], driven: bool) -> Option<Problem> {
    let at = e.c.pins().into_iter().find(|(p, _)| x.lib_pin(&e.c.refdes, p).is_some_and(|(q, _)| q == e.pin)).map(|(_, at)| at).or(Some(e.c.pos));
    let others = || highs.iter().filter(|h| h.refdes != e.c.refdes);
    let highest = |a: &&High, b: &&High| a.volts.total_cmp(&b.volts);
    if let Some(h) = others().filter(|h| h.volts > e.max_in() + 0.05).max_by(highest) {
        let maybe = if h.maybe { "。相手のピンを出力にしない使い方なら、そのままで構いません" } else { "" };
        return Some(Problem::new(
            Severity::Warning,
            format!("{} に、耐えられる電圧を超える信号が入ります: {} → {} まで", e.name(), h.what, volts(e.max_in())),
            at,
            &format!(
                "{} は {} で動いていて、このピンの電圧は {} までです (データシート: {})。超えると、中の保護ダイオードを通って電源へ電流が流れ込み、熱くなったり壊れたりします。間にレベル変換を入れるか (片方向なら抵抗 2 本の分圧、I²C なら BSS138 と抵抗)、信号の側の電源・プルアップを {} に合わせましょう{maybe}",
                e.c.refdes,
                volts(e.vcc),
                volts(e.max_in()),
                e.fam.source,
                volts(e.vcc),
            ),
        ));
    }
    // too low: what surely drives the net, or a microcontroller's pin into a plain input
    let h = others().filter(|h| !h.maybe || (e.dir == Dir::In && !driven)).max_by(highest)?;
    (h.volts > 0.5 && h.volts < e.vih() - 0.02).then(|| {
        Problem::new(
            Severity::Warning,
            format!("{} が High と読まないことがあります: {} → {} 以上が必要", e.name(), h.what, volts(e.vih())),
            at,
            &format!(
                "{} は電源 {} で、確実に High と読む電圧 (VIH) は {} 以上です (データシート: {})。中間の電圧でも、たまたま動くことはありますが、温度や部品の差で読み違えます。{} を {} の電源で動かすか、しきい値の低い HCT の品 (VIH 2.0 V) かレベル変換を間に入れましょう",
                e.c.refdes,
                volts(e.vcc),
                volts(e.vih()),
                e.fam.source,
                e.c.refdes,
                volts(h.volts)
            ),
        )
    })
}

/// The pull-ups of an I²C line against the time the line may take to rise and the current a part can pull low.
fn bus_pull_up(x: &Ctx, n: usize, ends: &[End], pulls: &[(&Component, f64, f64)]) -> Option<Problem> {
    let i2c = ends.iter().any(|e| e.dir == Dir::Drain && ["SDA", "SCL"].contains(&e.pin.to_ascii_uppercase().as_str()));
    let inside: Vec<(f64, f64)> = ends.iter().filter(|e| e.dir == Dir::Drain).filter_map(|e| e.fam.pull_up.map(|r| (r, e.vcc))).collect();
    let all: Vec<(f64, f64)> = pulls.iter().map(|(_, r, v)| (*r, *v)).chain(inside).collect();
    let g: f64 = all.iter().map(|(r, _)| 1.0 / r).sum();
    if !i2c || g <= 0.0 {
        return None;
    }
    let r = 1.0 / g;
    let v = all.iter().map(|(_, v)| *v).fold(0.0, f64::max);
    let c = PIN_F * ends.len() as f64 + WIRE_F;
    let rise = 0.8473 * r * c; // 30 % to 70 % of an RC
    let at = pulls.first().map(|(c, ..)| c.pos).or_else(|| ends.first().map(|e| e.c.pos));
    let name = &x.nets[n].name;
    if rise > 1000e-9 {
        let want = 1000e-9 / 0.8473 / c;
        return Some(Problem::new(
            Severity::Warning,
            format!("I²C の線 {name} のプルアップ {} が大きすぎます: 立ち上がり 約 {:.1} µs (1 µs まで)", ohms(r), rise * 1e6),
            at,
            &format!(
                "I²C の線は、プルアップの抵抗が線の容量を充電して High に戻ります。100 kHz では 1 µs、400 kHz では 0.3 µs までに上がる必要があります。容量は、IC のピン 1 本 10 pF と短い配線 20 pF で 約 {:.0} pF と見積もりました (配線が長いともっと増えます)。{:.0} kΩ 以下、ふつうは 4.7kΩ か 2.2kΩ にしましょう",
                c * 1e12,
                (want / 1e3).floor()
            ),
        ));
    }
    let i = (v - 0.4) / r;
    (i > 3.3e-3).then(|| {
        Problem::new(
            Severity::Warning,
            format!("I²C の線 {name} のプルアップが小さすぎます: 合わせて {}、Low のとき {:.1} mA", ohms(r), i * 1e3),
            at,
            &format!(
                "I²C の IC が Low に引ける電流は、規格で 3 mA (0.4 V のとき) です。それより多いと Low が下がりきらず、読み違えます。{} の電源なら、並んだ抵抗を合わせて {} 以上にしましょう。モジュールを何枚もつなぐと、中のプルアップが並列になって小さくなります",
                volts(v),
                ohms((v - 0.4) / 3e-3)
            ),
        )
    })
}

/// Resistors to GND or a supply, alone or through an LED, that take more than the output on the net may give.
fn too_much_current(x: &Ctx, n: usize, ends: &[End]) -> Option<Problem> {
    let e = ends.iter().find(|e| e.dir == Dir::Out || (e.dir == Dir::Both && ends.len() == 1))?;
    let max = e.fam.i_max?;
    let led = |c: &Component| c.kind == Kind::Led || c.custom.as_ref().is_some_and(|s| s.glyph == "led");
    // with the pin high (into GND) and low (from a supply), each added up
    let (mut high, mut low) = (0.0, 0.0);
    let mut parts: Vec<&str> = vec![];
    for p in &x.nets[n].pins {
        let Some(&c) = x.comp.get(p.refdes.as_str()) else { continue };
        if role(c) != Some('R') {
            continue;
        }
        let (Some((a, b)), Some(r)) = (x.ends(c), si_value(&c.value).filter(|r| *r > 0.0)) else { continue };
        let far = if a == n { b } else { a };
        let (end, drop) = match supply_volts(x, far) {
            Some(v) => (v, 0.0),
            // a resistor, then an LED to a known net: about 2 V stay on the LED
            None => {
                let pins = &x.nets[far].pins;
                let Some(l) = pins.iter().filter_map(|q| x.comp.get(q.refdes.as_str()).copied()).find(|q| pins.len() == 2 && led(q)) else { continue };
                let Some((a, b)) = x.ends(l) else { continue };
                let Some(v) = supply_volts(x, if a == far { b } else { a }) else { continue };
                (v, 2.0)
            }
        };
        let (h, l): (f64, f64) = (((e.vcc - end - drop) / r).max(0.0), ((end - drop) / r).max(0.0));
        if h.max(l) > 0.2 * max {
            parts.push(&c.refdes);
        }
        high += h;
        low += l;
    }
    let i = f64::max(high, low);
    (i > 1.1 * max).then(|| {
        Problem::new(
            Severity::Warning,
            format!("{} の出力から 約 {:.0} mA 流れます (1 本 {:.0} mA まで): {}", e.name(), i * 1e3, max * 1e3, parts.join("・")),
            Some(e.c.pos),
            &format!("IC の出力ピンが流せる電流には限りがあります (データシート: {})。超えると、High の電圧が下がり、熱で傷みます。抵抗を大きくするか、トランジスタか MOSFET を間に入れて、そちらに流しましょう", e.fam.source),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn part(name: &str, pins: &[(&str, &str, PinKind)]) -> CustomSymbol {
        let pins = pins.iter().map(|(n, name, kind)| SymPin { unit: 0, number: (*n).into(), name: (*name).into(), side: PinSide::Left, sim_only: false, gap: 0, kind: Some(*kind) }).collect();
        CustomSymbol { art: None, unit: 0, name: name.into(), prefix: "U".into(), pins, sim: None, ratings: None, glyph: String::new(), shops: Default::default(), programming: vec![], companions: vec![] }
    }

    fn hc() -> CustomSymbol {
        part("74HC00", &[("1", "1A", PinKind::Input), ("3", "1Y", PinKind::Output), ("7", "GND", PinKind::PowerIn), ("14", "VCC", PinKind::PowerIn)])
    }

    fn eeprom() -> CustomSymbol {
        part("24LC256", &[("5", "SDA", PinKind::Bidir), ("6", "SCL", PinKind::Input), ("4", "VSS", PinKind::PowerIn), ("8", "VCC", PinKind::PowerIn)])
    }

    fn label(s: &mut Schematic, i: usize, pin: &str, net: &str) {
        let pos = s.components[i].pins().into_iter().find(|(p, _)| p == pin).unwrap().1;
        s.labels.push(Label { pos, text: net.into() });
    }

    fn found(s: &Schematic) -> Vec<String> {
        let nets = extract(s);
        logic_problems(&Ctx::new(s, &nets)).into_iter().map(|p| p.message).collect()
    }

    /// Two gates: U1 on `v1` drives U2 on `v2`.
    fn gates(v1: &str, v2: &str, second: CustomSymbol) -> Schematic {
        let mut s = Schematic::default();
        let a = s.add_custom(hc(), "", "", (20, 20), 0);
        let b = s.add_custom(second, "", "", (80, 20), 0);
        for (i, v) in [(a, v1), (b, v2)] {
            label(&mut s, i, "14", v);
            label(&mut s, i, "7", "GND");
        }
        label(&mut s, a, "3", "SIG");
        label(&mut s, b, "1", "SIG");
        s
    }

    const NONE: Vec<String> = vec![];

    #[test]
    fn supply_names_and_sources_give_their_voltage() {
        for (n, v) in [("3V3", Some(3.3)), ("+5V", Some(5.0)), ("VCC_3.3V", Some(3.3)), ("1V8", Some(1.8)), ("12V", Some(12.0)), ("-12V", None), ("VCC", None), ("NET5", None), ("5VTOL", None), ("ADC1V", None)] {
            assert_eq!(volts_in_name(n), v, "{n}");
        }
        assert_eq!(source_high("PULSE(0 5 0 1n 1n 1m 2m)"), Some((5.0, false)));
        assert_eq!(source_high("3.3 AC 1"), Some((3.3, true)));
        assert_eq!(source_high("SIN(0 1 1k)"), None);
    }

    #[test]
    fn a_low_high_and_a_high_beyond_the_pin_are_pointed_out() {
        // 3.3 V into an HC on 5 V: 3.5 V wanted; the other way round: 3.8 V stood
        let m = found(&gates("3V3", "5V", hc()));
        assert!(m.len() == 1 && m[0].contains("High と読まない") && m[0].contains("3.5 V"), "{m:?}");
        let m = found(&gates("5V", "3V3", hc()));
        assert!(m.len() == 1 && m[0].contains("耐えられる電圧を超える") && m[0].contains("3.8 V"), "{m:?}");
        assert_eq!(found(&gates("5V", "5V", hc())), NONE);
        // an HCT on 5 V reads 3.3 V, and a supply that is not known says nothing
        let mut hct = hc();
        hct.name = "74HCT00".into();
        assert_eq!(found(&gates("3V3", "5V", hct)), NONE);
        assert_eq!(found(&gates("VCC", "5V", hc())), NONE);
    }

    #[test]
    fn an_i2c_pull_up_is_held_against_its_rise_time_its_current_and_the_parts_supply() {
        let bus = |r: &str, up: &str| {
            let mut s = Schematic::default();
            for x in [20, 80] {
                let u = s.add_custom(eeprom(), "", "", (x, 20), 0);
                label(&mut s, u, "8", "3V3");
                label(&mut s, u, "4", "GND");
                label(&mut s, u, "5", "SDA");
            }
            let i = s.add(Kind::Resistor, (50, 60), 0);
            s.components[i].value = r.into();
            label(&mut s, i, "1", up);
            label(&mut s, i, "2", "SDA");
            found(&s)
        };
        assert_eq!(bus("4.7k", "3V3"), NONE);
        let m = bus("100k", "3V3");
        assert!(m.len() == 1 && m[0].contains("大きすぎます") && m[0].contains("3.4 µs"), "{m:?}");
        let m = bus("470", "3V3");
        assert!(m.len() == 1 && m[0].contains("小さすぎます"), "{m:?}");
        // pulled up to 5 V: past the 4.3 V both parts stand
        let m = bus("4.7k", "5V");
        assert!(m.len() == 2 && m.iter().all(|t| t.contains("プルアップ R1 (5 V)")), "{m:?}");
    }

    #[test]
    fn an_output_that_gives_too_much_current_is_pointed_out() {
        let load = |r: &str| {
            let mut s = Schematic::default();
            let u = s.add_custom(hc(), "", "", (20, 20), 0);
            label(&mut s, u, "14", "5V");
            label(&mut s, u, "7", "GND");
            label(&mut s, u, "3", "Y");
            let i = s.add(Kind::Resistor, (60, 20), 0);
            s.components[i].value = r.into();
            label(&mut s, i, "1", "Y");
            label(&mut s, i, "2", "GND");
            found(&s)
        };
        assert_eq!(load("1k"), NONE);
        let m = load("100");
        assert!(m.len() == 1 && m[0].contains("50 mA"), "{m:?}");
    }

    #[test]
    fn every_family_has_its_levels() {
        for f in families() {
            assert!(!f.parts.is_empty() && !f.source.is_empty(), "{f:?}");
            assert!(f.vih.is_some() != f.vih_v.is_some() && f.vil.is_some() != f.vil_v.is_some() && f.over.is_some() != f.max_v.is_some(), "one of each pair: {f:?}");
            assert!(f.volts.is_some() == f.supply.is_empty(), "a supply or a fixed voltage: {f:?}");
        }
        assert_eq!(family("PICO2", "GP26/A0").unwrap().over, Some(0.3));
        assert_eq!(family("PICO2", "GP3").unwrap().max_v, Some(5.5));
        assert!(family("MAX3232IDR", "RIN1").is_none());
    }
}
