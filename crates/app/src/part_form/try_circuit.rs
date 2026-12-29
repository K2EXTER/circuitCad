//! 「試す回路」(候補 Q29): the part being made in the circuit its kind is usually tried in (a regulator with its capacitors and a load, an
//! op amp as a non-inverting amplifier, a MOSFET as a switch …), solved at once: what comes out, in a few lines, and the wave. The
//! circuit can then be opened as a schematic of its own. The values follow the part's ratings, so a 6 V part does not get 12 V.

use super::{FormRequest, PartForm, SimChoice};
use eframe::egui::{self, Color32};
use part_lib::PartDef;
use sch_core::{Kind, Label, Schematic, Wire};
use sim_core::{TranResult, TranSettings, format_value};

/// What a line of the result says about the part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// As it should be.
    Good,
    /// Works, but not as expected: worth a look at the model.
    Odd,
    /// A figure, with nothing to hold it against here.
    Figure,
}

/// A circuit for the part, solved.
#[derive(Clone, Debug)]
pub struct TryCircuit {
    pub title: &'static str,
    /// What the circuit does, for someone who has not seen it before.
    pub about: String,
    pub sch: Schematic,
    pub tstop: f64,
    /// The nets to look at.
    pub nets: Vec<&'static str>,
    pub lines: Vec<(Verdict, String)>,
    pub result: TranResult,
}

/// The circuit being put together: the parts in a row, joined by net labels (`tidy` draws the wires at the end).
struct Build {
    s: Schematic,
    x: i32,
}

impl Build {
    fn new() -> Self {
        Build { s: Schematic::default(), x: 0 }
    }

    fn label(&mut self, i: usize, pin: &str, net: &str) {
        let Some((_, at)) = self.s.components[i].pins().into_iter().find(|(n, _)| n == pin) else { return };
        let c = self.s.components[i].pos;
        let (dx, dy) = (at.0 - c.0, at.1 - c.1);
        let end = if dx.abs() >= dy.abs() { (at.0 + 2 * dx.signum(), at.1) } else { (at.0, at.1 + 2 * dy.signum()) };
        self.s.wires.push(Wire { a: at, b: end });
        self.s.labels.push(Label { pos: end, text: net.into() });
    }

    fn two(&mut self, kind: Kind, value: String, nets: [&str; 2]) {
        let i = self.s.add(kind, (self.x, 0), 0);
        self.x += 14;
        self.s.components[i].value = value;
        let pins: Vec<String> = self.s.components[i].pins().into_iter().map(|p| p.0).collect();
        // (a source's pins are + and -)
        for (p, n) in pins.iter().zip(nets) {
            self.label(i, p, n);
        }
    }

    fn source(&mut self, value: String, net: &str) {
        let i = self.s.add(Kind::VSource, (self.x, 0), 0);
        self.x += 14;
        self.s.components[i].value = value;
        self.label(i, "+", net);
        self.label(i, "-", "GND");
    }

    fn r(&mut self, ohms: f64, a: &str, b: &str) {
        self.two(Kind::Resistor, format_value(e24(ohms)), [a, b]);
    }

    /// The part itself, `nets` by pin number.
    fn part(&mut self, def: &PartDef, nets: &[(String, &str)]) {
        let sym = def.symbol();
        let half = sym.layout().hw + 6;
        self.x += half;
        let i = self.s.add_custom(sym, &def.default_value(), &def.footprint_name(), (self.x, 0), 0);
        self.x += half + 8;
        for (p, n) in nets {
            self.label(i, p, n);
        }
    }

    fn run(&self, tstop: f64) -> Result<TranResult, String> {
        let c = sim_core::from_schematic(&self.s).map_err(|e| e.first().map(|e| e.to_string()).unwrap_or_default())?;
        sim_core::transient(&c, &TranSettings { tstop, tstep: tstop / 500.0, uic: false }).map_err(|e| e.to_string())
    }

    fn done(self, title: &'static str, about: String, tstop: f64, nets: &[&'static str], judge: impl Fn(&TranResult) -> Vec<(Verdict, String)>) -> Result<TryCircuit, String> {
        let result = self.run(tstop).map_err(|e| i18n::trf!("試しの回路を計算できませんでした: {e}"))?;
        let lines = judge(&result);
        let sch = sch_core::tidy::tidy(&self.s, None).map(|t| t.0).unwrap_or(self.s);
        Ok(TryCircuit { title, about, sch, tstop, nets: nets.to_vec(), lines, result })
    }
}

/// The nearest value of the E24 row.
fn e24(v: f64) -> f64 {
    const ROW: [f64; 25] = [1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1, 10.0];
    let v = v.max(1e-3);
    let d = 10f64.powf(v.log10().floor());
    let m = ROW.iter().copied().min_by(|a, b| (a * d / v).ln().abs().total_cmp(&(b * d / v).ln().abs())).unwrap_or(1.0);
    m * d
}

fn volts(r: &TranResult, net: &str) -> Vec<f64> {
    r.signals.iter().find(|s| s.name == format!("V({net})")).map(|s| s.values.clone()).unwrap_or_default()
}

/// The value at time `t`.
fn at(r: &TranResult, net: &str, t: f64) -> f64 {
    let v = volts(r, net);
    let k = r.time.iter().position(|x| *x >= t).unwrap_or(r.time.len().saturating_sub(1));
    v.get(k).copied().unwrap_or(f64::NAN)
}

/// The least and the greatest value from `t` on.
fn range(r: &TranResult, net: &str, t: f64) -> (f64, f64) {
    let v = volts(r, net);
    r.time.iter().zip(&v).filter(|(x, _)| **x >= t).fold((f64::MAX, f64::MIN), |(lo, hi), (_, v)| (lo.min(*v), hi.max(*v)))
}

fn shown(v: f64, unit: &str) -> String {
    if v.abs() < 1e-9 || !v.is_finite() {
        return format!("0 {unit}");
    }
    // three figures; "9.57m" and V: 9.57 mV
    let step = 10f64.powf(v.abs().log10().floor() - 2.0);
    let text = format_value((v / step).round() * step);
    let number = text.trim_end_matches(|c: char| !c.is_ascii_digit());
    format!("{number} {}{unit}", &text[number.len()..])
}

fn verdict(ok: bool) -> Verdict {
    if ok { Verdict::Good } else { Verdict::Odd }
}

/// The circuit for the part, by its symbol and the names of its pins.
pub fn try_circuit(def: &PartDef) -> Result<TryCircuit, String> {
    if def.sim.is_none() {
        return Err(i18n::tr("モデルがありません。「② シミュレーション」でモデルを作るか貼ると、試せます").to_string());
    }
    let sym = def.symbol();
    let pin = |names: &[&str]| -> Option<String> {
        let name = |p: &part_lib::PinDef| p.name.to_ascii_uppercase().replace(['\u{2212}', '\u{2013}'], "-");
        names.iter().find_map(|n| def.pins.iter().find(|p| p.unit == 0 && name(p) == *n).map(|p| p.number.clone()))
    };
    let (v_max, i_max) = (def.ratings.as_ref().and_then(|r| r.v_max), def.ratings.as_ref().and_then(|r| r.i_max));
    // a supply within 80 % of what the part stands
    let supply = |want: f64| v_max.map_or(want, |m| want.min((m * 0.8 * 10.0).floor() / 10.0));
    let glyph = sym.glyph.as_str();
    let (g, d, s) = (pin(&["G", "GATE"]), pin(&["D", "DRAIN"]), pin(&["S", "SOURCE"]));
    let (b, c, e) = (pin(&["B", "BASE"]), pin(&["C", "COLLECTOR"]), pin(&["E", "EMITTER"]));
    let (a, k) = (pin(&["A", "ANODE", "A1"]), pin(&["K", "CATHODE", "A2"]));
    if let (true, Some(g), Some(d), Some(s)) = (matches!(glyph, "nmos" | "pmos"), g, d, s) {
        return mosfet(def, glyph == "pmos", [g, d, s], supply(12.0), i_max);
    }
    if let (true, Some(b), Some(c), Some(e)) = (matches!(glyph, "npn" | "pnp"), b, c.clone(), e.clone()) {
        return bjt(def, glyph == "pnp", [b, c, e], supply(5.0), i_max);
    }
    if let (Some(a), Some(k), Some(c), Some(e)) = (a.clone(), k.clone(), c, e) {
        return opto(def, [a, k, c, e], supply(5.0));
    }
    // (a diode's two pins, whatever they are called)
    let two = (def.pins.len() == 2).then(|| [a.unwrap_or_else(|| def.pins[0].number.clone()), k.unwrap_or_else(|| def.pins[1].number.clone())]);
    if let Some([a, k]) = two.clone().filter(|p| p[0] != p[1]) {
        match glyph {
            "diode" | "schottky" => return rectifier(def, [a, k], v_max, i_max),
            "led" => return led(def, [a, k]),
            "zener" | "tvs" | "tvs_bi" => return clamp(def, [a, k]),
            _ => {}
        }
    }
    let plus = pin(&["IN+", "+IN", "INP", "1IN+", "IN1+", "+"]);
    let minus = pin(&["IN-", "-IN", "INN", "1IN-", "IN1-", "-"]);
    let out = pin(&["OUT", "VOUT", "VO", "1OUT", "OUT1", "O"]);
    let vp = pin(&["V+", "VCC", "VDD", "VS+", "VCC+", "VS"]);
    let vn = pin(&["V-", "VEE", "VSS", "GND", "VS-", "VCC-"]);
    if let (Some(p), Some(m), Some(o), Some(vp), Some(vn)) = (plus, minus, out.clone(), vp, vn) {
        if glyph == "comparator" || def.category.contains("コンパレータ") {
            return comparator(def, [p, m, o, vp, vn], supply(5.0));
        }
        return opamp(def, [p, m, o, vp, vn], supply(10.0));
    }
    let gnd = pin(&["GND", "VSS"]);
    let adj = pin(&["ADJ"]);
    if let (Some(i), Some(o), true) = (pin(&["IN", "VIN", "VI"]), out, gnd.is_some() || adj.is_some()) {
        if let Some(fb) = pin(&["FB", "SW", "LX"]) {
            let name = def.pins.iter().find(|p| p.number == fb).map_or("", |p| p.name.as_str());
            return Err(i18n::trf!("{name} のピンがある電源 IC の試しの回路は、まだ用意していません (分圧の抵抗やコイルの値が、部品ごとに違うため)"));
        }
        let on = ["EN", "SHDN", "CE", "ON"].iter().filter_map(|n| pin(&[n])).collect();
        return regulator(def, [i, o], gnd, adj, on, pin(&["SENSE", "SNS"]), supply(12.0), v_max, i_max);
    }
    Err(i18n::tr("この種類の部品には、決まった試しの回路がまだありません。いまあるのは、レギュレータ (固定・ADJ)・オペアンプ・コンパレータ・MOSFET・トランジスタ・ダイオード・LED・ツェナー・TVS・フォトカプラです").to_string())
}

#[allow(clippy::too_many_arguments)]
fn regulator(def: &PartDef, [i, o]: [String; 2], gnd: Option<String>, adj: Option<String>, on: Vec<String>, sense: Option<String>, first: f64, v_max: Option<f64>, i_max: Option<f64>) -> Result<TryCircuit, String> {
    let build = |vin: f64, load: f64| {
        let mut b = Build::new();
        b.source(format!("PULSE(0 {vin} 100u 100u 100u 1 2)"), "IN");
        b.two(Kind::Capacitor, "1u".into(), ["IN", "GND"]);
        let mut nets = vec![(i.clone(), "IN"), (o.clone(), "OUT")];
        nets.extend(gnd.iter().map(|p| (p.clone(), "GND")));
        nets.extend(adj.iter().map(|p| (p.clone(), "ADJ")));
        nets.extend(on.iter().map(|p| (p.clone(), "IN")));
        nets.extend(sense.iter().map(|p| (p.clone(), "OUT")));
        b.part(def, &nets);
        if adj.is_some() {
            // (240 Ω carries the current an LM317 needs; with 720 Ω below it 1.25 V becomes 5 V)
            b.r(240.0, "OUT", "ADJ");
            b.r(750.0, "ADJ", "GND");
        }
        b.two(Kind::Capacitor, "10u".into(), ["OUT", "GND"]);
        b.r(load, "OUT", "GND");
        b
    };
    const T: f64 = 5e-3;
    // the output first, on a light load: the input and the load follow from it
    let light = build(first, 1e4).run(T).map_err(|e| i18n::trf!("試しの回路を計算できませんでした: {e}"))?;
    let v0 = at(&light, "OUT", T);
    if !(v0 > 0.3 && v0.is_finite()) {
        return build(first, 1e4).done("レギュレータ", i18n::trf!("入力 {first} V をかけ、出力に 10 kΩ をつないだ回路です"), T, &["IN", "OUT"], |r| {
            vec![(Verdict::Odd, i18n::trf!("出力が {} しか出ません。モデルの端子の選び方 (IN・OUT・GND) と、出力電圧の値を確かめてください", shown(at(r, "OUT", T), "V")))]
        });
    }
    let vin = ((v0 + 3.0) * 2.0).ceil() / 2.0;
    let vin = v_max.map_or(vin, |m| vin.min((m * 0.8 * 10.0).floor() / 10.0));
    let amps = (0.3 * i_max.unwrap_or(0.1)).clamp(1e-3, 0.1);
    let load = e24(v0 / amps);
    build(vin, load).done(
        "レギュレータ",
        i18n::trf!("入力を {vin} V まで立ち上げ、出力に {}Ω の負荷 (約 {}) と、入出力のコンデンサをつないだ回路です", format_value(load), shown(v0 / load, "A")),
        T,
        &["IN", "OUT"],
        |r| {
            let (v, (_, top)) = (at(r, "OUT", T), range(r, "OUT", 0.0));
            let mut l = vec![(Verdict::Figure, i18n::trf!("出力 {} (負荷 {})。データシートの出力電圧と比べてください", shown(v, "V"), shown(v / load, "A")))];
            l.push((verdict((v0 - v).abs() < 0.03 * v0), i18n::trf!("負荷をつなぐ前から {} 下がりました", shown((v0 - v).max(0.0), "V"))));
            l.push((verdict(top < 1.1 * v), i18n::trf!("立ち上がりの山は {}", shown(top, "V"))));
            l
        },
    )
}

fn opamp(def: &PartDef, [p, m, o, vp, vn]: [String; 5], total: f64) -> Result<TryCircuit, String> {
    let half = (total / 2.0 * 10.0).floor() / 10.0;
    let amp = if half >= 4.0 { 0.1 } else { 0.05 };
    let mut b = Build::new();
    b.source(format!("SIN(0 {amp} 1k)"), "IN");
    b.source(format!("{half}"), "VCC");
    b.source(format!("{}", -half), "VEE");
    b.part(def, &[(p, "IN"), (m, "FB"), (o, "OUT"), (vp, "VCC"), (vn, "VEE")]);
    b.r(10e3, "OUT", "FB");
    b.r(1e3, "FB", "GND");
    b.r(10e3, "OUT", "GND");
    b.done("オペアンプ (非反転増幅)", i18n::trf!("±{half} V の電源で、1 kHz・{amp} V の正弦波を 11 倍 (1 + 10k ÷ 1k) にする回路です"), 4e-3, &["IN", "OUT"], |r| {
        let (lo, hi) = range(r, "OUT", 2e-3);
        let gain = (hi - lo) / 2.0 / amp;
        let mid = (hi + lo) / 2.0;
        vec![(verdict((gain / 11.0 - 1.0).abs() < 0.05), i18n::trf!("増幅は {gain:.2} 倍 (計算では 11 倍)")), (verdict(mid.abs() < 0.1 * half), i18n::trf!("出力の中心のずれは {}", shown(mid, "V")))]
    })
}

fn comparator(def: &PartDef, [p, m, o, vp, vn]: [String; 5], vcc: f64) -> Result<TryCircuit, String> {
    let mid = (vcc * 0.4 * 10.0).round() / 10.0;
    let mut b = Build::new();
    b.source(format!("SIN({mid} {} 1k)", mid / 2.0), "IN");
    b.source(format!("{vcc}"), "VCC");
    b.source(format!("{mid}"), "REF");
    b.part(def, &[(p, "IN"), (m, "REF"), (o, "OUT"), (vp, "VCC"), (vn, "GND")]);
    b.r(10e3, "VCC", "OUT");
    b.done("コンパレータ", i18n::trf!("1 kHz の正弦波を {mid} V と比べ、上なら High、下なら Low を出す回路です (出力は 10 kΩ で {vcc} V に引き上げ)"), 3e-3, &["IN", "REF", "OUT"], |r| {
        let (lo, hi) = range(r, "OUT", 1e-3);
        vec![(verdict(hi > 0.8 * vcc), i18n::trf!("High は {}", shown(hi, "V"))), (verdict(lo < 0.2 * vcc), i18n::trf!("Low は {}", shown(lo, "V")))]
    })
}

/// A switch's two states: the voltage left over it while it is on, and whether it lets go.
fn switch_lines(on: f64, off: f64, supply: f64, amps: f64, what: &str) -> Vec<(Verdict, String)> {
    vec![
        (verdict(on < 0.2 * supply), i18n::trf!("オンのとき {what} は {} (電流 {})", shown(on, "V"), shown(amps, "A"))),
        (verdict(off > 0.95 * supply), if off > 0.95 * supply { i18n::tr("オフのとき、電流は流れません").to_string() } else { i18n::trf!("オフのとき {what} が {} しかなく、切れていません", shown(off, "V")) }),
    ]
}

fn mosfet(def: &PartDef, high: bool, [g, d, s]: [String; 3], vdd: f64, i_max: Option<f64>) -> Result<TryCircuit, String> {
    // the gate from a 5 V logic output; a P channel's source is that supply
    let vdd = if high { vdd.min(5.0) } else { vdd };
    let amps = (0.2 * i_max.unwrap_or(0.5)).clamp(1e-3, 0.5);
    let load = e24(vdd / amps);
    let mut b = Build::new();
    b.source(format!("{vdd}"), "VDD");
    b.source(if high { format!("PULSE({vdd} 0 200u 1u 1u 400u 1m)") } else { "PULSE(0 5 200u 1u 1u 400u 1m)".into() }, "IN");
    b.r(100.0, "IN", "GATE");
    b.r(100e3, "GATE", if high { "VDD" } else { "GND" });
    b.part(def, &[(g, "GATE"), (d, "OUT"), (s, if high { "VDD" } else { "GND" })]);
    b.r(load, if high { "GND" } else { "VDD" }, "OUT");
    let about = if high { i18n::trf!("ゲートを 0 V にすると、{vdd} V の電源を {}Ω の負荷につなぐスイッチです (上側)", format_value(load)) } else { i18n::trf!("ゲートに 5 V をかけると、{vdd} V の電源で {}Ω の負荷を動かすスイッチです (下側)", format_value(load)) };
    b.done("MOSFET のスイッチ", about, 2e-3, &["IN", "OUT"], |r| {
        let over = |t: f64| if high { vdd - at(r, "OUT", t) } else { at(r, "OUT", t) };
        let mut l = switch_lines(over(500e-6), over(900e-6), vdd, (vdd - over(500e-6)) / load, "Vds");
        if l[0].0 == Verdict::Odd {
            l.push((Verdict::Odd, i18n::tr("5 V のゲートでは開ききりません。Vth の値を確かめるか、ゲートの電圧を上げて使う部品です").to_string()));
        }
        l
    })
}

fn bjt(def: &PartDef, high: bool, [bp, c, e]: [String; 3], vcc: f64, i_max: Option<f64>) -> Result<TryCircuit, String> {
    let amps = (0.2 * i_max.unwrap_or(0.1)).clamp(1e-3, 0.02);
    let (rc, rb) = (e24(vcc / amps), e24((vcc - 0.7) / (amps / 20.0)));
    let mut b = Build::new();
    b.source(format!("{vcc}"), "VCC");
    b.source(if high { format!("PULSE({vcc} 0 200u 1u 1u 400u 1m)") } else { format!("PULSE(0 {vcc} 200u 1u 1u 400u 1m)") }, "IN");
    b.r(rb, "IN", "BASE");
    b.part(def, &[(bp, "BASE"), (c, "OUT"), (e, if high { "VCC" } else { "GND" })]);
    b.r(rc, if high { "GND" } else { "VCC" }, "OUT");
    let about = i18n::trf!("ベースに約 {} を流して、{}Ω の負荷 (約 {}) を入り切りするスイッチです", shown((vcc - 0.7) / rb, "A"), format_value(rc), shown(vcc / rc, "A"));
    b.done("トランジスタのスイッチ", about, 2e-3, &["IN", "OUT"], |r| {
        let over = |t: f64| if high { vcc - at(r, "OUT", t) } else { at(r, "OUT", t) };
        switch_lines(over(500e-6), over(900e-6), vcc, (vcc - over(500e-6)) / rc, "Vce")
    })
}

fn opto(def: &PartDef, [a, k, c, e]: [String; 4], vcc: f64) -> Result<TryCircuit, String> {
    let mut b = Build::new();
    b.source("PULSE(0 5 200u 1u 1u 1m 3m)".into(), "IN");
    b.r(390.0, "IN", "LED");
    b.source(format!("{vcc}"), "VCC");
    b.part(def, &[(a, "LED"), (k, "GND"), (c, "OUT"), (e, "GND")]);
    b.r(10e3, "VCC", "OUT");
    b.done("フォトカプラ", i18n::trf!("LED に約 10 mA を流すと、10 kΩ で {vcc} V に引き上げた出力が Low になる回路です"), 3e-3, &["IN", "OUT"], |r| {
        let mut l = vec![(Verdict::Figure, i18n::trf!("LED の電圧は {} (電流 {})", shown(at(r, "LED", 1e-3), "V"), shown((5.0 - at(r, "LED", 1e-3)) / 390.0, "A")))];
        l.extend(switch_lines(at(r, "OUT", 1.1e-3), at(r, "OUT", 2.9e-3), vcc, (vcc - at(r, "OUT", 1.1e-3)) / 10e3, "Vce"));
        l
    })
}

fn rectifier(def: &PartDef, [a, k]: [String; 2], v_max: Option<f64>, i_max: Option<f64>) -> Result<TryCircuit, String> {
    let v = v_max.map_or(5.0, |m| (m * 0.4).min(5.0));
    let load = e24(v / (0.1 * i_max.unwrap_or(0.1)).clamp(1e-3, 0.05));
    let mut b = Build::new();
    b.source(format!("SIN(0 {v} 1k)"), "IN");
    b.part(def, &[(a, "IN"), (k, "OUT")]);
    b.r(load, "OUT", "GND");
    b.done("ダイオードの整流", i18n::trf!("±{v} V の 1 kHz の正弦波から、プラスの側だけを {}Ω の負荷に通す回路です", format_value(load)), 3e-3, &["IN", "OUT"], |r| {
        let (lo, hi) = range(r, "OUT", 1e-3);
        vec![(verdict((0.05..1.5).contains(&(v - hi))), i18n::trf!("順方向の電圧は {} (電流 {})", shown(v - hi, "V"), shown(hi / load, "A"))), (verdict(lo > -0.1 * v), i18n::trf!("逆向きの半分では、出力は {}", shown(lo, "V")))]
    })
}

fn led(def: &PartDef, [a, k]: [String; 2]) -> Result<TryCircuit, String> {
    let mut b = Build::new();
    b.source("PULSE(0 5 200u 1u 1u 1m 2m)".into(), "IN");
    b.r(330.0, "IN", "LED");
    b.part(def, &[(a, "LED"), (k, "GND")]);
    b.done("LED を光らせる", i18n::tr("5 V から 330 Ω を通して LED に電流を流す回路です").to_string(), 2e-3, &["IN", "LED"], |r| {
        let v = at(r, "LED", 1e-3);
        vec![(verdict((1.0..4.2).contains(&v)), i18n::trf!("順方向の電圧は {} (電流 {})。データシートの VF と比べてください", shown(v, "V"), shown((5.0 - v) / 330.0, "A")))]
    })
}

fn clamp(def: &PartDef, [a, k]: [String; 2]) -> Result<TryCircuit, String> {
    // where it clamps, from a high voltage through a large resistor: the circuit follows from it
    let mut t = Build::new();
    t.source("1000".into(), "IN");
    t.r(1e6, "IN", "OUT");
    t.part(def, &[(a.clone(), "GND"), (k.clone(), "OUT")]);
    let v0 = at(&t.run(1e-3).map_err(|e| i18n::trf!("試しの回路を計算できませんでした: {e}"))?, "OUT", 1e-3);
    if !(0.5..900.0).contains(&v0) {
        return Err(i18n::tr("電圧を止める働きが見つかりません。モデルの降伏電圧 (BV) と、A・K の向きを確かめてください").to_string());
    }
    let top = (v0 * 1.5).ceil();
    let r = e24((top - v0) / 5e-3);
    let mut b = Build::new();
    b.source(format!("PULSE(0 {top} 0 2m 2m 1u 5m)"), "IN");
    b.r(r, "IN", "OUT");
    b.part(def, &[(a, "GND"), (k, "OUT")]);
    b.done("電圧を止める", i18n::trf!("入力を 0 から {top} V まで上げ、{}Ω を通した先の電圧が頭打ちになるのを見る回路です", format_value(r)), 4e-3, &["IN", "OUT"], |res| {
        let (_, hi) = range(res, "OUT", 0.0);
        let half = at(res, "OUT", 2e-3 * 0.5 * v0 / top);
        vec![(Verdict::Figure, i18n::trf!("頭打ちの電圧は {} (約 {} のとき)。データシートの値と比べてください", shown(hi, "V"), shown((top - hi) / r, "A"))), (verdict((half / (0.5 * v0) - 1.0).abs() < 0.05), i18n::trf!("半分の電圧では、ほとんど流れません (出力 {})", shown(half, "V")))]
    })
}

impl PartForm {
    /// Solves the circuit for the part as it is now and opens the window.
    pub fn try_part(&mut self) {
        self.try_out = Some(self.to_def().and_then(|d| try_circuit(&d)));
    }

    /// The circuit in the window, to be opened.
    pub fn take_try(&mut self) -> Option<TryCircuit> {
        self.try_out.take()?.ok()
    }

    /// 「試す回路…」 in the bar at the bottom.
    pub(super) fn try_button(&mut self, ui: &mut egui::Ui) {
        let why = if self.sim == SimChoice::None {
            Some("モデルがありません。「② シミュレーション」で作るか貼ると押せます")
        } else if self.to_def().is_err() {
            Some("入力に誤りがあります。右の赤い行を直すと押せます")
        } else {
            None
        };
        if crate::widgets::unless(ui, why, egui::Button::new(i18n::tr("試す回路…")))
            .on_hover_text(i18n::tr("この部品を、種類ごとの決まった回路 (レギュレータなら入力・負荷・コンデンサ、オペアンプなら非反転増幅、MOSFET ならスイッチ) に入れて、すぐに計算します。電圧は、定格の中に収まるように決めます。結果が出たら、回路図として開くこともできます"))
            .clicked()
        {
            self.try_part();
        }
    }

    pub(super) fn try_window(&mut self, ctx: &egui::Context) {
        let Some(out) = self.try_out.take() else { return };
        let (mut open, mut again) = (true, false);
        egui::Window::new(i18n::tr("試す回路")).open(&mut open).default_size([520.0, 470.0]).resizable(true).show(ctx, |ui| {
            crate::widgets::window_body(ui, |ui| {
                match &out {
                    Err(e) => {
                        ui.colored_label(crate::theme::warn(), i18n::tr_dyn(e));
                    }
                    Ok(t) => {
                        crate::widgets::section_heading(ui, t.title);
                        ui.label(&t.about);
                        ui.add_space(4.0);
                        for (v, l) in &t.lines {
                            let (mark, color) = match v {
                                Verdict::Good => ("✔", crate::theme::ok()),
                                Verdict::Odd => ("⚠", crate::theme::warn()),
                                Verdict::Figure => ("・", ui.visuals().text_color()),
                            };
                            ui.horizontal_top(|ui| {
                                ui.colored_label(color, mark);
                                ui.add(egui::Label::new(egui::RichText::new(l).color(color)).wrap());
                            });
                        }
                        ui.add_space(4.0);
                        wave(ui, t);
                        if crate::widgets::primary_button_wide(ui, None, "この回路を回路図として開く")
                            .on_hover_text(i18n::tr("試しの回路を、新しい回路図として開き、過渡解析をします。値を変えて、続きを試せます。いまの回路図に保存していない変更があれば、先に聞きます。部品作成の中身は「作りかけの部品」に残ります"))
                            .clicked()
                        {
                            self.request = Some(FormRequest::OpenTry);
                        }
                    }
                }
                if crate::widgets::segment_row(ui, &[("もう一度計算する", None)])[0].clone().on_hover_text(i18n::tr("モデルや定格を直したあとに押します")).clicked() {
                    again = true;
                }
            });
        });
        if open {
            self.try_out = Some(out);
        }
        if again {
            self.try_part();
        }
    }
}

/// The nets over time.
fn wave(ui: &mut egui::Ui, t: &TryCircuit) {
    use crate::plot;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 190.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, Color32::from_rgb(18, 20, 24));
    let inner = egui::Rect::from_min_max(rect.min + egui::vec2(44.0, 8.0), rect.max - egui::vec2(20.0, 20.0));
    let waves: Vec<(&str, Vec<f64>)> = t.nets.iter().map(|n| (*n, volts(&t.result, n))).filter(|w| !w.1.is_empty()).collect();
    let (lo, hi) = waves.iter().flat_map(|w| &w.1).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    if waves.is_empty() || hi < lo {
        return;
    }
    let pad = ((hi - lo) * 0.08).max(1e-6);
    let (lo, hi) = (lo - pad, hi + pad);
    let to = |x: f64, y: f64| egui::pos2(inner.left() + (x / t.tstop) as f32 * inner.width(), inner.bottom() - ((y - lo) / (hi - lo)) as f32 * inner.height());
    let (grid, ink) = (Color32::from_gray(48), Color32::from_gray(165));
    let font = egui::FontId::proportional(11.0);
    let (ys, step) = plot::nice_ticks(lo, hi, 5);
    for y in ys {
        painter.line_segment([to(0.0, y), to(t.tstop, y)], egui::Stroke::new(1.0, grid));
        painter.text(to(0.0, y) - egui::vec2(4.0, 0.0), egui::Align2::RIGHT_CENTER, plot::axis_label(y, step), font.clone(), ink);
    }
    let (xs, step) = plot::nice_ticks(0.0, t.tstop, 6);
    for x in xs {
        painter.line_segment([to(x, lo), to(x, hi)], egui::Stroke::new(1.0, grid));
        painter.text(to(x, lo) + egui::vec2(0.0, 3.0), egui::Align2::CENTER_TOP, format!("{}s", plot::axis_label(x, step)), font.clone(), ink);
    }
    for (k, (_, v)) in waves.iter().enumerate() {
        let pts: Vec<egui::Pos2> = t.result.time.iter().zip(v).map(|(x, y)| to(*x, *y)).collect();
        painter.add(egui::Shape::line(pts, egui::Stroke::new(1.8, plot::series(k))));
    }
    ui.horizontal(|ui| {
        for (k, (n, _)) in waves.iter().enumerate() {
            ui.label(egui::RichText::new(format!("■ {n}")).small().color(plot::series(k)));
        }
        ui.label(egui::RichText::new(i18n::tr("(縦は電圧 V)")).small().weak());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> std::sync::Arc<Vec<PartDef>> {
        crate::schematic::SchEditor::default().library.clone()
    }

    /// Bundled parts of every kind, whose models are known to be right: each gets its circuit, and every line of it is good.
    #[test]
    fn the_bundled_parts_pass_their_circuits() {
        let lib = library();
        for (name, title) in [
            ("AMS1117-3.3", "レギュレータ"),
            ("LM7805", "レギュレータ"),
            ("LM317", "レギュレータ"),
            ("LM358", "オペアンプ (非反転増幅)"),
            ("MCP6001", "オペアンプ (非反転増幅)"),
            ("LM393", "コンパレータ"),
            ("AO3400A", "MOSFET のスイッチ"),
            ("AO3401A", "MOSFET のスイッチ"),
            ("2N3904", "トランジスタのスイッチ"),
            ("2N3906", "トランジスタのスイッチ"),
            ("1N4007", "ダイオードの整流"),
            ("1N5819", "ダイオードの整流"),
            ("1N4733A", "電圧を止める"),
            ("PC817", "フォトカプラ"),
        ] {
            let d = lib.iter().find(|d| d.name == name).or_else(|| lib.iter().find(|d| d.name.starts_with(name))).unwrap_or_else(|| panic!("{name}"));
            let t = try_circuit(d).unwrap_or_else(|e| panic!("{}: {e}", d.name));
            assert_eq!(t.title, title, "{}", d.name);
            assert!(t.lines.iter().all(|l| l.0 != Verdict::Odd), "{}: {:?}", d.name, t.lines);
            // within the ratings the part has
            if let Some(m) = d.ratings.as_ref().and_then(|r| r.v_max) {
                assert!(t.nets.iter().all(|n| range(&t.result, n, 0.0).1 <= m), "{}", d.name);
            }
            // the drawn sheet is the solved circuit, without a loose end
            let errors: Vec<_> = sch_core::erc(&t.sch).into_iter().filter(|p| p.severity == sch_core::Severity::Error).map(|p| p.message).collect();
            assert!(errors.is_empty(), "{}: {errors:?}", d.name);
        }
    }

    /// The figures are the part's: 3.3 V out of a 3.3 V regulator, 5 V out of an LM317 with 240 Ω and 750 Ω.
    #[test]
    fn the_output_is_the_parts_own() {
        let lib = library();
        for (name, want) in [("AMS1117-3.3", 3.3), ("LM7805", 5.0), ("LM317", 1.25 * (1.0 + 750.0 / 240.0))] {
            let t = try_circuit(lib.iter().find(|d| d.name.starts_with(name)).unwrap()).unwrap();
            let v = at(&t.result, "OUT", t.tstop);
            assert!((v / want - 1.0).abs() < 0.03, "{name}: {v}");
        }
    }

    /// A model with its terminals the wrong way round shows here, before the part is saved.
    #[test]
    fn a_wrong_model_is_told() {
        let lib = library();
        let mut d = lib.iter().find(|d| d.name == "2N3904").unwrap().clone();
        d.sim.as_mut().unwrap().pins.rotate_left(1);
        let t = try_circuit(&d).unwrap();
        assert!(t.lines.iter().any(|l| l.0 == Verdict::Odd), "{:?}", t.lines);
        d.sim = None;
        assert!(try_circuit(&d).unwrap_err().contains("モデルがありません"));
        // a part no circuit is made for says which there are
        let e = try_circuit(lib.iter().find(|d| d.name.starts_with("74HC595")).unwrap()).unwrap_err();
        assert!(e.contains("オペアンプ"), "{e}");
    }

    #[test]
    fn figures_are_written_with_their_unit() {
        for (v, unit, want) in [(3.30214, "V", "3.3 V"), (0.0095712, "V", "9.57 mV"), (0.10003, "A", "100 mA"), (-0.033, "V", "-33 mV"), (1e-12, "A", "0 A")] {
            assert_eq!(shown(v, unit), want);
        }
    }

    #[test]
    fn values_of_the_e24_row() {
        for (v, want) in [(32.0, 33.0), (1000.0, 1000.0), (0.95, 0.91), (9700.0, 10000.0)] {
            assert!((e24(v) / want - 1.0).abs() < 1e-9, "{v}: {}", e24(v));
        }
    }
}
