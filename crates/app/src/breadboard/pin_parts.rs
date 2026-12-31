//! The parts a real chip speaks to on its own pins (avr-sim's c/pin_parts.c): on SPI, one wire, and by their timing. Each is found by its
//! model's name (`PIN_...`), its wires are followed to the chip's pins, and each step it is given what it measures of the circuit and the
//! room; what it does (a display's segments, a colour, the echo) goes on the sources of its model.

use super::live::{net_volts, Mcu, I2cSensor};
use avr_sim::{PinPart, PART_OUT};
use sim_core::{Element, TranRun, Waveform};

/// The kind of a part by its model's name.
pub fn kind_of(model: &str) -> Option<PinPart> {
    Some(match model {
        "PIN_MCP3008" => PinPart::Mcp3008,
        "PIN_MAX7219" => PinPart::Max7219,
        "PIN_25LC256" => PinPart::Eeprom25lc256,
        "PIN_23LC1024" => PinPart::Sram23lc1024,
        "PIN_DS18B20" => PinPart::Ds18b20,
        "PIN_DHT22" => PinPart::Dht22,
        "PIN_WS2812B" => PinPart::Ws2812b,
        "PIN_HCSR04" => PinPart::HcSr04,
        "PIN_HX711" => PinPart::Hx711,
        "PIN_MCP3208" => PinPart::Mcp3208,
        "PIN_MCP3204" => PinPart::Mcp3204,
        "PIN_MCP3202" => PinPart::Mcp3202,
        "PIN_MCP4131" => PinPart::Mcp4131,
        "PIN_MCP4921" | "PIN_MCP4922" => PinPart::Mcp4922,
        _ => return None,
    })
}

/// How many of `pins` after the supply and the ground are wires to the chip.
fn wires(kind: PinPart) -> usize {
    match kind {
        PinPart::Mcp3008 | PinPart::Mcp3208 | PinPart::Mcp3204 | PinPart::Mcp3202 | PinPart::Mcp4922 | PinPart::Eeprom25lc256 | PinPart::Sram23lc1024 => 4,
        PinPart::Max7219 | PinPart::Mcp4131 => 3,
        PinPart::Ds18b20 | PinPart::Dht22 | PinPart::Ws2812b => 1,
        PinPart::HcSr04 | PinPart::Hx711 => 2,
    }
}

/// The names of a part's pins, in the order of `PinSensor::nets`: supply, ground, the wires to the chip (`PinPart`'s order), then what
/// it measures, its DOUT for the next in a chain, or a pin that has to be high.
pub fn pins(kind: PinPart) -> &'static [&'static str] {
    match kind {
        PinPart::Mcp3008 | PinPart::Mcp3208 | PinPart::Mcp3204 => &["VDD", "DGND", "CS/SHDN", "CLK", "DIN", "DOUT", "CH0", "CH1", "CH2", "CH3", "CH4", "CH5", "CH6", "CH7", "VREF"],
        PinPart::Max7219 => &[
            "V+", "GND", "LOAD", "CLK", "DIN", "DOUT", "SEGG", "SEGF", "SEGE", "SEGD", "SEGC", "SEGB", "SEGA", "SEGDP", "DIG0", "DIG1", "DIG2", "DIG3", "DIG4", "DIG5", "DIG6",
            "DIG7",
        ],
        PinPart::Eeprom25lc256 => &["VCC", "VSS", "CS", "SCK", "SI", "SO", "HOLD"],
        PinPart::Sram23lc1024 => &["VCC", "VSS", "CS", "SCK", "SI/SIO0", "SO/SIO1", "HOLD/SIO3"],
        PinPart::Ds18b20 => &["VDD", "GND", "DQ"],
        PinPart::Dht22 => &["VDD", "GND", "DATA"],
        PinPart::Ws2812b => &["VDD", "VSS", "DIN", "DOUT"],
        PinPart::HcSr04 => &["VCC", "GND", "TRIG", "ECHO", "DIST"],
        PinPart::Hx711 => &["DVDD", "AGND", "PD_SCK", "DOUT", "INA+", "INA-", "INB+", "INB-", "AVDD", "RATE"],
        PinPart::Mcp3202 => &["VDD/VREF", "VSS", "CS/SHDN", "CLK", "DIN", "DOUT", "CH0", "CH1"],
        PinPart::Mcp4131 => &["VDD", "VSS", "CS", "SCK", "SDI/SDO"],
        PinPart::Mcp4922 => &["VDD", "AVSS", "CS", "SCK", "SDI", "LDAC", "VREFA", "VREFB", "SHDN"],
    }
}

/// The lowest supply each runs on (V; the data sheets').
fn vmin(kind: PinPart) -> f64 {
    match kind {
        PinPart::Mcp3008 | PinPart::Mcp3208 | PinPart::Mcp3204 | PinPart::Mcp3202 | PinPart::Mcp4131 | PinPart::Mcp4922 => 2.7,
        PinPart::Max7219 => 4.0,
        PinPart::Eeprom25lc256 | PinPart::Sram23lc1024 => 2.5,
        PinPart::Ds18b20 => 3.0,
        PinPart::Dht22 => 3.3 * 0.97,
        PinPart::Ws2812b => 3.5,
        PinPart::HcSr04 => 4.5,
        PinPart::Hx711 => 2.6,
    }
}

/// The most a part is given before it is taken for dead (its rating is the watch's).
const VMAX: f64 = 7.5;
/// A resistor in series with a wire up to this much is looked through (the 330 ohm before a WS2812B, a protection resistor).
const SERIES_OHM: f64 = 2200.0;
/// A DS18B20 without a supply of its own lives this long on its wire's last High (s).
const PARASITE_S: f64 = 0.02;

/// One such part on the board.
pub struct PinSensor {
    pub refdes: String,
    pub kind: PinPart,
    nets: Vec<Option<String>>,
    /// What it keeps without its supply (an EEPROM's bytes; empty: as new), and the count of its changes then.
    pub bytes: Vec<u8>,
    writes: u32,
    /// The chip it is wired to and its number there. A chain of WS2812B is one part there: `place` is the LED's place in it.
    pub on: Option<(String, usize)>,
    place: usize,
    /// What it last did to its model's sources.
    did: Option<[f64; PART_OUT]>,
    /// A MAX7219's LEDs: each by its element's name, its digit and its segment's bit; and the mean current of each now (A).
    wired: Vec<(String, usize, usize)>,
    pub lights: Vec<(String, f64)>,
    /// A WS2812B's colour as shown (red, green, blue).
    pub colour: [u8; 3],
    high_at: f64,
}

fn same(a: &Option<String>, b: &Option<String>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
}

/// The nets a net reaches: itself, and the other side of a small resistor in series with it.
fn reach(net: &Option<String>, circuit: &sim_core::Circuit) -> Vec<Option<String>> {
    let mut out = vec![net.clone()];
    let Some(n) = net.as_deref().and_then(|n| circuit.find_node(n)) else { return out };
    for e in &circuit.elements {
        // (a part's own resistor on the board, not one inside a model)
        if let Element::Resistor { name, a, b, r, .. } = e
            && !name.contains('.')
            && *r <= SERIES_OHM
            && (*a == n || *b == n)
        {
            let other = if *a == n { *b } else { *a };
            if other != 0 {
                out.push(Some(circuit.names[other].clone()));
            }
        }
    }
    out
}

impl PinSensor {
    pub fn new(refdes: String, kind: PinPart, nets: Vec<Option<String>>, bytes: Vec<u8>) -> PinSensor {
        PinSensor { refdes, kind, nets, bytes, writes: 0, on: None, place: 0, did: None, wired: vec![], lights: vec![], colour: [0; 3], high_at: f64::NEG_INFINITY }
    }

    fn volts(&self, run: &TranRun, k: usize) -> f64 {
        net_volts(run, &self.nets[k]) - net_volts(run, &self.nets[1])
    }

    fn powered(&mut self, run: &TranRun) -> bool {
        let v = self.volts(run, 0);
        let ok = (vmin(self.kind)..=VMAX).contains(&v) && self.nets[1].is_some();
        match self.kind {
            // through its wire: while that is pulled up between the transfers
            PinPart::Ds18b20 if v < 0.5 => {
                if self.volts(run, 2) > vmin(self.kind) {
                    self.high_at = run.time();
                }
                self.nets[1].is_some() && run.time() - self.high_at < PARASITE_S
            }
            PinPart::Eeprom25lc256 | PinPart::Sram23lc1024 => ok && self.volts(run, 6) > 0.5 * v,
            PinPart::Hx711 => ok && self.volts(run, 8) > vmin(self.kind),
            _ => ok,
        }
    }

    /// What it measures now (`Avr::set_part`).
    fn sees(&self, run: &TranRun, room_c: f64, humidity: f64) -> Vec<f64> {
        let v = |k| self.volts(run, k);
        match self.kind {
            PinPart::Mcp3008 | PinPart::Mcp3208 | PinPart::Mcp3204 => (6..15).map(v).collect(),
            PinPart::Mcp3202 => vec![v(6), v(7), v(0)],
            // (the MCP4921 has no SHDN pin)
            PinPart::Mcp4922 => vec![v(6), v(7), f64::from(u8::from(v(5) > 0.5 * v(0))), f64::from(u8::from(self.nets[8].is_none() || v(8) > 0.5 * v(0)))],
            PinPart::Ds18b20 => vec![room_c, f64::from(u8::from(v(0) > vmin(self.kind)))],
            PinPart::Dht22 => vec![room_c, humidity],
            PinPart::HcSr04 => vec![v(4)],
            PinPart::Hx711 => vec![v(4), v(5), v(6), v(7), v(8), f64::from(u8::from(v(9) > 0.5 * v(0)))],
            _ => vec![],
        }
    }

    /// The LEDs between a MAX7219's segment pins and its digit pins, whatever part they are in.
    fn find_leds(&mut self, circuit: &sim_core::Circuit) {
        let node = |k: usize| self.nets[k].as_deref().and_then(|n| circuit.find_node(n));
        let (segments, digits): (Vec<_>, Vec<_>) = ((6..14).map(node).collect(), (14..22).map(node).collect());
        self.wired = circuit
            .elements
            .iter()
            .filter_map(|e| {
                let Element::Diode { name, a, k, .. } = e else { return None };
                let at = |of: &[Option<usize>], n: usize| of.iter().position(|x| *x == Some(n));
                Some((name.clone(), at(&digits, *k)?, at(&segments, *a)?))
            })
            .collect();
    }

    /// The scan (800 times a second) is far too quick to solve the circuit by: each LED gets the mean of its current, and the circuit the
    /// sum. Gives that sum (A).
    fn light(&mut self, run: &TranRun, out: &[f64; PART_OUT]) -> f64 {
        // the segment's current RSET asks for
        let peak = run.voltage(&format!("{}.is", self.refdes)).unwrap_or(0.0).max(0.0);
        let mean = if out[8] > 0.0 { peak * out[9] / out[8] } else { 0.0 };
        self.lights = self.wired.iter().map(|(n, digit, bit)| (n.clone(), if out[*digit] as u32 >> bit & 1 == 1 { mean } else { 0.0 })).collect();
        self.lights.iter().map(|l| l.1).sum()
    }

    /// What it does, put on its model's sources.
    fn act(&mut self, run: &mut TranRun, out: [f64; PART_OUT]) {
        if self.did == Some(out) {
            return;
        }
        let was = self.did.replace(out);
        let name = |s: String| format!("{}.{s}", self.refdes);
        match self.kind {
            // (what its lit segments take)
            PinPart::Max7219 => {
                run.set_source(&name("Vl".into()), Waveform::Dc(out[0]));
            }
            PinPart::Ws2812b => {
                for (k, s) in ["Vr", "Vg", "Vb"].into_iter().enumerate().filter(|(k, _)| was.is_none_or(|w| w[*k] != out[*k])) {
                    run.set_source(&name(s.into()), Waveform::Dc(out[k] / 255.0));
                }
            }
            PinPart::HcSr04 => {
                run.set_source(&name("Vecho".into()), Waveform::Dc(out[0]));
            }
            PinPart::Mcp4131 => {
                // the tap; which of the ends and the wiper are connected (shut down: the A end off, the wiper at the B end)
                let (on, tap) = (out[1] as u32, if self.did.is_some_and(|d| d[1] as u32 & 8 == 0) { 0.0 } else { out[0] });
                run.set_source(&name("Vn".into()), Waveform::Dc(tap));
                for (s, c) in [("Vb", on & 1 != 0), ("Vw", on & 2 != 0), ("Va", on & 4 != 0 && on & 8 != 0)] {
                    run.set_source(&name(s.into()), Waveform::Dc(f64::from(u8::from(c))));
                }
            }
            PinPart::Mcp4922 => {
                for (k, s) in ["a", "b"].into_iter().enumerate().filter(|(k, _)| was.is_none_or(|w| w[2 * k..2 * k + 2] != out[2 * k..2 * k + 2])) {
                    run.set_source(&name(format!("Vc{s}")), Waveform::Dc(out[2 * k]));
                    // shut down, only the feedback's 500 kohm to ground stays
                    run.set_resistance(&name(format!("Ro{s}")), if out[2 * k + 1] == 1.0 { 1.0 } else { 1e9 });
                }
            }
            _ => {}
        }
    }
}

/// Puts the parts whose wires reach the chip `m`'s pins on it (from when its program starts).
pub fn attach(parts: &mut [PinSensor], m: &Mcu, chip: &mut avr_sim::Board, circuit: &sim_core::Circuit) {
    let def = chip.def;
    let pin = |net: &Option<String>| {
        let near = reach(net, circuit);
        near.iter().find_map(|n| m.nets.iter().position(|x| same(x, n))).and_then(|p| def.port_bit(p as u8))
    };
    // what each DOUT feeds: a chain's next hears it through no pin of the chip
    let feeds = |a: &PinSensor, b: &PinSensor, dout: usize, din: usize| reach(&a.nets[dout], circuit).iter().any(|n| same(n, &b.nets[din]));
    for i in 0..parts.len() {
        let kind = parts[i].kind;
        if parts[i].on.is_some() || matches!(kind, PinPart::Max7219 | PinPart::Ws2812b) {
            continue;
        }
        let w: Vec<_> = parts[i].nets[2..2 + wires(kind)].iter().map(pin).collect();
        // every wire but a data line that is not used has to be there; the first is a must for all
        if w.iter().any(Option::is_none) && !(wires(kind) == 4 && w[..3].iter().all(Option::is_some)) {
            continue;
        }
        let serial = parts[i].refdes.bytes().fold(0x5EED_u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let id = chip.avr.add_part(kind, &w, if kind == PinPart::Ds18b20 { serial } else { 0 }, &parts[i].bytes);
        parts[i].on = id.map(|id| (m.refdes.clone(), id));
    }
    // the display drivers: the first of a chain by its DIN, then each by the DOUT before it
    loop {
        let next = (0..parts.len()).filter(|i| parts[*i].kind == PinPart::Max7219 && parts[*i].on.is_none()).find_map(|i| {
            let p = &parts[i];
            let (load, clk) = (pin(&p.nets[2])?, pin(&p.nets[3])?);
            if let Some(din) = pin(&p.nets[4]) {
                return Some((i, [Some(load), Some(clk), Some(din)], 0));
            }
            let before = parts.iter().find(|q| q.kind == PinPart::Max7219 && q.on.as_ref().is_some_and(|(r, _)| *r == m.refdes) && feeds(q, p, 5, 4))?;
            Some((i, [Some(load), Some(clk), None], before.on.as_ref()?.1 as u32 + 1))
        });
        let Some((i, w, num)) = next else { break };
        let Some(id) = chip.avr.add_part(PinPart::Max7219, &w, num, &[]) else { break };
        parts[i].on = Some((m.refdes.clone(), id));
        parts[i].find_leds(circuit);
    }
    // the colour LEDs: a chain is one part
    for i in 0..parts.len() {
        if parts[i].kind != PinPart::Ws2812b || parts[i].on.is_some() {
            continue;
        }
        let Some(din) = pin(&parts[i].nets[2]) else { continue };
        let mut chain = vec![i];
        while let Some(j) = (0..parts.len()).find(|j| parts[*j].kind == PinPart::Ws2812b && !chain.contains(j) && parts[*j].on.is_none() && feeds(&parts[*chain.last().unwrap()], &parts[*j], 3, 2)) {
            chain.push(j);
        }
        let Some(id) = chip.avr.add_part(PinPart::Ws2812b, &[Some(din)], chain.len() as u32, &[]) else { continue };
        for (place, j) in chain.into_iter().enumerate() {
            parts[j].on = Some((m.refdes.clone(), id));
            parts[j].place = place;
        }
    }
}

/// Before the chip runs its step: what each of its parts measures.
pub fn give(parts: &mut [PinSensor], refdes: &str, chip: &mut avr_sim::Board, run: &TranRun, room_c: f64, humidity: f64) {
    for p in parts.iter_mut() {
        let Some((_, id)) = p.on.as_ref().filter(|(r, _)| r == refdes) else { continue };
        // (a chain lives with its first LED)
        if p.place == 0 {
            let id = *id;
            let on = p.powered(run);
            chip.avr.set_part(id, on, &p.sees(run, room_c, humidity));
        }
    }
}

/// After it: what the parts do.
pub fn take(parts: &mut [PinSensor], refdes: &str, chip: &avr_sim::Board, run: &mut TranRun) {
    for p in parts.iter_mut() {
        let Some((_, id)) = p.on.clone().filter(|(r, _)| r == refdes) else { continue };
        let mut out = chip.avr.part_out(id);
        if let Some((mem, writes)) = chip.avr.part_mem(id) {
            match p.kind {
                PinPart::Ws2812b => {
                    let c = mem.get(p.place * 3..p.place * 3 + 3).filter(|_| p.powered(run)).map_or([0; 3], |c| [c[1], c[0], c[2]]);
                    p.colour = c;
                    for (o, v) in out.iter_mut().zip(c) {
                        *o = v as f64;
                    }
                }
                PinPart::Eeprom25lc256 | PinPart::Ds18b20 if writes != p.writes => {
                    p.writes = writes;
                    p.bytes = mem.to_vec();
                }
                _ => {}
            }
        }
        if p.kind == PinPart::Max7219 {
            // (rounded: the current RSET sets ripples a little with the supply)
            let sum = (p.light(run, &out) * 1e4).round() / 1e4;
            out = [0.0; PART_OUT];
            out[0] = sum;
        }
        p.act(run, out);
    }
}

/// Whether anything on the board measures the air's humidity.
pub fn humid(i2c: &[I2cSensor], parts: &[PinSensor]) -> bool {
    use super::live::I2cKind;
    i2c.iter().any(|s| matches!(s.kind, I2cKind::Sht31 | I2cKind::Chip(avr_sim::Chip::Bme280))) || parts.iter().any(|p| p.kind == PinPart::Dht22)
}
