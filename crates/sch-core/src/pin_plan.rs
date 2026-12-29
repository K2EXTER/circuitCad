//! A symbol's pins laid out by what they do (候補 Q28), the way data sheets and hand-drawn libraries have them: supplies on top, grounds at
//! the bottom, inputs and controls on the left, outputs on the right, and the pins of one job (a port, SPI, the analog inputs)
//! together with a gap between the jobs. It is a proposal: the part form puts it in and the person drags what they want otherwise.
//!
//! What a pin does is told by its kind (`PinKind`) and its name. A pin neither says goes with its like (`PA0`…`PA7`), and those
//! groups fill up the shorter side.

use crate::{PinKind, PinSide, SymPin};

/// A pin's place: the pin (its index in the list given), its side, and the empty places before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub from: usize,
    pub side: PinSide,
    pub gap: u8,
}

/// What a group of pins is for; on a side the groups stand in this order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Job {
    /// The current's way through a converter: VIN on the left, VOUT and SW on the right.
    Power,
    Signal,
    /// Pins of one name with a number (IN1 IN2, Q0 … Q7).
    Like(String),
    Analog,
    Clock,
    Bus(&'static str),
    Port(String),
    Control,
    SimOnly,
    Nc,
}

/// Where a pin wants to be; `Either`: with its group on the side that has room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    Top,
    Bottom,
    Left,
    Right,
    Either,
}

/// The name's first word in capitals, without the bar of an active-low pin ("~RESET" and "/RESET" are RESET).
fn head(name: &str) -> String {
    let n = name.trim().to_ascii_uppercase().replace(['\u{2212}', '\u{2013}'], "-");
    let n = n.trim_start_matches(['~', '/', '!', '\\']);
    // (what follows a slash or a bracket are the pin's other functions; "D+/TX" is D+)
    n.split(['/', '(', ' ', ',']).next().unwrap_or("").trim_end_matches('#').to_string()
}

/// "PA10" → ("PA", 10); None without a number at the end.
fn numbered(h: &str) -> Option<(&str, u32)> {
    let base = h.trim_end_matches(|c: char| c.is_ascii_digit());
    (base.len() < h.len()).then(|| h[base.len()..].parse().ok().map(|n| (base, n)))?
}

fn is_ground(h: &str) -> bool {
    let base = h.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "GND" | "VSS" | "AGND" | "DGND" | "PGND" | "SGND" | "AVSS" | "DVSS" | "PVSS" | "VSSA" | "GNDA" | "GNDD" | "VEE" | "V-" | "EP" | "PAD" | "EPAD" | "TAB" | "POWERPAD" | "THERMAL" | "COM-")
}

fn is_supply(h: &str) -> bool {
    let base = h.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "VCC" | "VDD" | "AVDD" | "DVDD" | "PVDD" | "AVCC" | "DVCC" | "PVCC" | "VDDA" | "VDDD" | "VDDIO" | "IOVDD" | "VCCIO" | "VCCA" | "VCCB" | "VBAT" | "VBUS" | "VS" | "V+" | "VM" | "VMOT" | "VPP" | "VBB")
        || matches!(h, "3V3" | "5V" | "3.3V" | "1V8")
}

fn is_input_supply(h: &str) -> bool {
    matches!(h.trim_end_matches(|c: char| c.is_ascii_digit()), "VIN" | "PVIN" | "AVIN" | "IN" | "VI" | "INPUT")
}

/// The switch node and what hangs on it: with the outputs, whatever the data sheet's type column calls them (TI: "P").
fn is_switch(h: &str) -> bool {
    matches!(h.trim_end_matches(|c: char| c.is_ascii_digit()), "SW" | "LX" | "PH" | "BST" | "BOOST" | "CBST" | "CBOOT") || h == "BOOT"
}

fn bus_of(h: &str) -> Option<&'static str> {
    Some(match h {
        "SDA" | "SCL" | "ALERT" | "SMBA" => "I2C",
        "SCK" | "SCLK" | "MOSI" | "MISO" | "SDI" | "SDO" | "CS" | "NCS" | "NSS" | "SS" | "DIN" | "DOUT" | "DRDY" | "COPI" | "CIPO" => "SPI",
        "TX" | "RX" | "TXD" | "RXD" | "RTS" | "CTS" | "DTR" | "DSR" | "DCD" | "RI" => "UART",
        "D+" | "D-" | "DP" | "DM" | "UD+" | "UD-" | "USB_DP" | "USB_DM" => "USB",
        _ => return None,
    })
}

fn is_clock(h: &str) -> bool {
    matches!(h.trim_end_matches(|c: char| c.is_ascii_digit()), "XTAL" | "XI" | "XO" | "XIN" | "XOUT" | "OSC" | "OSC_IN" | "OSC_OUT" | "OSCI" | "OSCO")
}

fn is_control(h: &str) -> bool {
    matches!(h, "EN" | "RST" | "NRST" | "RESET" | "RESETN" | "BOOT0" | "SHDN" | "SHUTDOWN" | "MODE" | "SYNC" | "STBY" | "STANDBY" | "PWDN" | "PD" | "SLEEP" | "OE" | "CE" | "MR" | "TEST" | "SS/TR" | "RT" | "TR" | "SEL")
}

fn is_output(h: &str) -> bool {
    let core = h.trim_start_matches(|c: char| c.is_ascii_digit());
    let base = core.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "OUT" | "OUTA" | "OUTB" | "VOUT" | "VO" | "AO" | "BO" | "Y" | "Q" | "QN" | "FB" | "PG" | "PGOOD" | "POK" | "SENSE" | "FAULT" | "INT" | "IRQ")
}

fn is_input(h: &str) -> bool {
    let core = h.trim_start_matches(|c: char| c.is_ascii_digit());
    let base = core.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "IN" | "IN+" | "IN-" | "+IN" | "-IN" | "INA" | "INB" | "INP" | "INN" | "PWM" | "PWMA" | "PWMB" | "CLK" | "COMP" | "ADJ" | "SET" | "ILIM" | "CLR" | "PRE" | "SER" | "TRIG" | "THR")
}

/// A name of an analog input or reference of a converter.
fn is_analog(h: &str) -> bool {
    let base = h.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "AIN" | "AN" | "ADC" | "AINP" | "AINN" | "AINCOM" | "VREF" | "REF" | "AREF" | "REFP" | "REFN" | "REFIN" | "VREF+" | "VREF-")
}

/// A port of a microcontroller: PA, PB, GPIO, IO, D, A.
fn port_of(h: &str) -> Option<&str> {
    let (base, _) = numbered(h)?;
    let port = base.len() == 2 && base.starts_with('P') && base.ends_with(|c: char| c.is_ascii_uppercase());
    (port || matches!(base, "GPIO" | "GP" | "IO" | "P" | "D" | "A")).then_some(base)
}

/// The proposal for the pins of a symbol (every unit on its own, the units one after another).
pub fn plan(pins: &[SymPin]) -> Vec<Placed> {
    let units = pins.iter().map(|p| p.unit).max().unwrap_or(0);
    (0..=units).flat_map(|u| plan_unit(pins, u)).collect()
}

fn plan_unit(pins: &[SymPin], unit: u8) -> Vec<Placed> {
    let own: Vec<usize> = (0..pins.len()).filter(|i| pins[*i].unit == unit).collect();
    let heads: Vec<String> = pins.iter().map(|p| head(&p.name)).collect();
    // a converter or a regulator: its input supply is what goes through it, not what feeds it
    let converts = own.iter().any(|&i| is_switch(&heads[i]) || pins[i].kind == Some(PinKind::PowerOut) || matches!(heads[i].as_str(), "VOUT" | "VO")) || own.iter().any(|&i| heads[i] == "OUT") && own.iter().any(|&i| matches!(heads[i].as_str(), "GND" | "ADJ"));
    let likes = |base: &str| own.iter().filter(|&&j| numbered(&heads[j]).is_some_and(|(b, _)| b == base)).count();
    // the pins of each job that has a place, with where they want to be
    let mut groups: Vec<(Job, Want, Vec<usize>)> = vec![];
    for &i in &own {
        let (h, kind) = (heads[i].as_str(), pins[i].kind.or_else(|| PinKind::guess_from_name(&pins[i].name)));
        let (job, want) = if pins[i].sim_only {
            (Job::SimOnly, Want::Left)
        } else if kind == Some(PinKind::Nc) {
            (Job::Nc, Want::Right)
        } else if is_ground(h) {
            (Job::Power, Want::Bottom)
        } else if is_switch(h) {
            (Job::Power, Want::Right)
        } else if converts && is_input_supply(h) {
            (Job::Power, Want::Left)
        } else if kind == Some(PinKind::PowerOut) {
            (Job::Power, Want::Right)
        } else if is_supply(h) || kind == Some(PinKind::PowerIn) {
            (Job::Power, Want::Top)
        } else if let Some(p) = port_of(h) {
            (Job::Port(p.to_string()), Want::Either)
        } else if let Some(b) = bus_of(h) {
            (Job::Bus(b), Want::Either)
        } else if is_clock(h) {
            (Job::Clock, Want::Left)
        } else if is_control(h) {
            (Job::Control, Want::Left)
        } else if is_analog(h) {
            (Job::Analog, if kind == Some(PinKind::Output) { Want::Right } else { Want::Left })
        } else {
            let side = match kind {
                Some(PinKind::Input) => Want::Left,
                Some(PinKind::Output | PinKind::OpenDrain) => Want::Right,
                _ if is_output(h) => Want::Right,
                _ if is_input(h) => Want::Left,
                _ => Want::Either,
            };
            match numbered(h) {
                Some((base, _)) if likes(base) >= 3 => (Job::Like(base.to_string()), side),
                _ => (Job::Signal, side),
            }
        };
        match groups.iter_mut().find(|g| g.0 == job && g.1 == want) {
            Some(g) => g.2.push(i),
            None => groups.push((job, want, vec![i])),
        }
    }
    for (job, _, v) in groups.iter_mut() {
        if matches!(job, Job::Port(_) | Job::Like(_) | Job::Analog) {
            v.sort_by_key(|&i| numbered(&heads[i]).map_or((String::new(), 0), |(b, n)| (b.to_string(), n)));
        }
    }
    // the ones with no side of their own fill the shorter one, the largest first; a very long group is cut in two
    let (mut free, mut placed): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.1 == Want::Either);
    let total: usize = free.iter().map(|g| g.2.len()).sum();
    if let Some(k) = free.iter().position(|g| g.2.len() > 16 && g.2.len() * 10 > total * 6) {
        let (_, _, v) = &mut free[k];
        let second = v.split_off(v.len().div_ceil(2));
        let job = free[k].0.clone();
        placed.push((job, Want::Right, second));
        free[k].1 = Want::Left;
        placed.push(free.remove(k));
    }
    free.sort_by(|a, b| b.2.len().cmp(&a.2.len()).then(a.0.cmp(&b.0)));
    for (job, _, v) in free {
        let long = |w: Want| placed.iter().filter(|g| g.1 == w).map(|g| g.2.len()).sum::<usize>();
        let side = if long(Want::Left) < long(Want::Right) { Want::Left } else { Want::Right };
        placed.push((job, side, v));
    }
    placed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = vec![];
    for (want, side) in [(Want::Left, PinSide::Left), (Want::Right, PinSide::Right), (Want::Top, PinSide::Top), (Want::Bottom, PinSide::Bottom)] {
        let of: Vec<_> = placed.iter().filter(|g| g.1 == want).collect();
        // (a short side needs no gaps: its pins are read at a glance)
        let spaced = of.iter().map(|g| g.2.len()).sum::<usize>() > 5;
        for (k, g) in of.iter().enumerate() {
            for (j, &i) in g.2.iter().enumerate() {
                out.push(Placed { from: i, side, gap: u8::from(spaced && k > 0 && j == 0) });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "left: A B | C / right: …" of a plan: the names a side, a bar for a gap.
    fn shown(names: &[&str]) -> [String; 4] {
        let pins: Vec<SymPin> = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let (name, unit) = n.split_once('@').map_or((*n, 0), |(n, u)| (n, u.parse().unwrap()));
                SymPin { number: (i + 1).to_string(), name: name.into(), side: PinSide::Left, sim_only: false, gap: 0, kind: None, unit }
            })
            .collect();
        let p = plan(&pins);
        let mut seen: Vec<usize> = p.iter().map(|x| x.from).collect();
        seen.sort();
        assert_eq!(seen, (0..names.len()).collect::<Vec<_>>(), "every pin once");
        [PinSide::Left, PinSide::Right, PinSide::Top, PinSide::Bottom].map(|s| p.iter().filter(|x| x.side == s).map(|x| format!("{}{}", if x.gap > 0 { "| " } else { "" }, pins[x.from].name)).collect::<Vec<_>>().join(" "))
    }

    #[test]
    fn the_usual_parts_as_their_data_sheets_draw_them() {
        for (names, left, right, top, bottom) in [
            (&["OUT", "GND", "IN"][..], "IN", "OUT", "", "GND"),
            (&["OUT", "IN-", "IN+", "V-", "V+"], "IN- IN+", "OUT", "V+", "V-"),
            // TI's buck: SW and BST with the outputs although the table calls them power
            (&["RT", "EN", "VIN", "GND", "SW", "BST", "SS", "FB"], "VIN RT EN", "SW BST FB SS", "", "GND"),
            // a motor driver: two supplies on top, both grounds below
            (&["VM", "VCC", "AIN1", "AIN2", "PWMA", "STBY", "AO1", "AO2", "PGND", "GND"], "PWMA AIN1 AIN2 STBY", "AO1 AO2", "VM VCC", "PGND GND"),
        ] {
            assert_eq!(shown(names), [left, right, top, bottom].map(String::from), "{names:?}");
        }
    }

    #[test]
    fn a_microcontroller_by_ports() {
        let mut names = vec!["VDD", "VSS", "NRST"];
        let ports: Vec<String> = (0..8).rev().map(|i| format!("PA{i}")).chain((0..6).map(|i| format!("PB{i}/TIM1"))).collect();
        names.extend(ports.iter().map(String::as_str));
        let [left, right, top, bottom] = shown(&names);
        // the port in the order of its bits, one port a side, the reset apart from it
        assert_eq!(right, "PA0 PA1 PA2 PA3 PA4 PA5 PA6 PA7");
        assert_eq!(left, "PB0/TIM1 PB1/TIM1 PB2/TIM1 PB3/TIM1 PB4/TIM1 PB5/TIM1 | NRST");
        assert_eq!((top.as_str(), bottom.as_str()), ("VDD", "VSS"));
    }

    #[test]
    fn a_converter_has_its_bus_opposite_its_inputs() {
        let [left, right, ..] = shown(&["AIN0", "AIN1", "AIN2", "AIN3", "REFP", "REFN", "SCLK", "DIN", "DOUT", "CS", "DRDY", "AVDD", "DGND"]);
        assert!(left.contains("AIN0 AIN1 AIN2 AIN3") && left.contains("REFP"), "{left}");
        assert_eq!(right, "SCLK DIN DOUT CS DRDY");
    }

    #[test]
    fn units_are_laid_out_each_on_its_own() {
        let pins = ["OUT", "IN-", "IN+", "V-", "V+", "IN+@1", "IN-@1", "OUT@1"];
        assert_eq!(shown(&pins), ["IN- IN+ IN+ IN-", "OUT OUT", "V+", "V-"].map(String::from));
        assert_eq!(plan(&[]), vec![]);
    }

    #[test]
    fn one_long_port_is_on_both_sides() {
        let names: Vec<String> = (0..30).map(|i| format!("GPIO{i}")).collect();
        let [left, right, ..] = shown(&names.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((left.split(' ').count(), right.split(' ').count()), (15, 15));
        assert!(left.starts_with("GPIO0 GPIO1 ") && right.starts_with("GPIO15 "));
    }
}
