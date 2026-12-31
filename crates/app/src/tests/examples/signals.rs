//! The samples of inputs, outputs, buses and drivers: buttons, UART, USB, PWM, relays, motors.

use super::*;

/// Generates docs/examples/reset_circuit.schjson: the auto-reset of an Arduino board. V1 = 5 V supply, V2 = the DTR line of
/// the USB-serial adapter (high, then low for good at 1 ms), R1 = 10k pull-up of RESET, C1 = 100n coupling DTR to RESET:
/// `cargo test -p app write_reset_example -- --ignored`
#[test]
#[ignore]
fn write_reset_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (12, 0), 0);
    s.components[v2].value = "PULSE(5 0 1m 1u 1u 8m 20m)".into();
    label(&mut s, v2, "+", "DTR");
    label(&mut s, v2, "-", "GND");
    let r1 = s.add(Kind::Resistor, (24, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "VCC");
    label(&mut s, r1, "2", "RESET");
    let c1 = s.add(Kind::Capacitor, (34, 0), 1);
    s.components[c1].value = "100n".into();
    label(&mut s, c1, "1", "DTR");
    label(&mut s, c1, "2", "RESET");
    std::fs::write(root.join("reset_circuit.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/pullup_input.schjson: an input pin read through a pull-up. V1 = 5 V, R1 = 10k pull-up, R2 = the
/// button (100Meg = open, a few ohms = pressed; open it is also the pin's leakage), C2 = pin capacitance, C3 = a 2 pF
/// coupling from a noisy line V2 (5 V, 100 kHz): `cargo test -p app write_pullup_example -- --ignored`
#[test]
#[ignore]
fn write_pullup_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (12, 0), 0);
    s.components[v2].value = "SIN(0 5 100k)".into();
    label(&mut s, v2, "+", "NOISE");
    label(&mut s, v2, "-", "GND");
    let r1 = s.add(Kind::Resistor, (24, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "VCC");
    label(&mut s, r1, "2", "IN");
    let r2 = s.add(Kind::Resistor, (34, 0), 1);
    s.components[r2].value = "100Meg".into();
    label(&mut s, r2, "1", "IN");
    label(&mut s, r2, "2", "GND");
    let c2 = s.add(Kind::Capacitor, (44, 0), 1);
    s.components[c2].value = "5p".into();
    label(&mut s, c2, "1", "IN");
    label(&mut s, c2, "2", "GND");
    let c3 = s.add(Kind::Capacitor, (54, 0), 1);
    s.components[c3].value = "2p".into();
    label(&mut s, c3, "1", "NOISE");
    label(&mut s, c3, "2", "IN");
    std::fs::write(root.join("pullup_input.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/pin_led.schjson: an output pin (High = V1 5 V behind R2 = 25 ohm, the pin's output resistance)
/// driving a LED through R1: `cargo test -p app write_pin_led_example -- --ignored`
#[test]
#[ignore]
fn write_pin_led_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "HIGH");
    label(&mut s, v1, "-", "GND");
    // R1 = the series resistor (added first, so it gets the number 1), R2 = the pin's output resistance
    let r1 = s.add(Kind::Resistor, (22, 0), 1);
    s.components[r1].value = "330".into();
    label(&mut s, r1, "1", "PIN");
    label(&mut s, r1, "2", "LED");
    let r2 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r2].value = "25".into();
    label(&mut s, r2, "1", "HIGH");
    label(&mut s, r2, "2", "PIN");
    let d1 = s.add(Kind::Led, (32, 0), 1);
    label(&mut s, d1, "A", "LED");
    label(&mut s, d1, "K", "GND");
    std::fs::write(root.join("pin_led.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/level_shift.schjson: a 5 V logic signal (V3, 0 - 5 V, 10 kHz, behind 100 ohm) brought down to 3.3 V
/// two ways: a divider (R1 1k + R2 2k, net D33) and a BSS138 shifter (gate on 3.3 V, 10k pull-ups to 5 V on net H and to
/// 3.3 V on net L): `cargo test -p app write_level_shift_example -- --ignored`
#[test]
#[ignore]
fn write_level_shift_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "BSS138").unwrap();
    let mut s = sch_core::Schematic::default();
    // supplies and the 5 V side signal: V1 = 5 V, V2 = 3.3 V, V3 = the signal
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "V5");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (10, 0), 0);
    s.components[v2].value = "3.3".into();
    label(&mut s, v2, "+", "V33");
    label(&mut s, v2, "-", "GND");
    let v3 = s.add(Kind::VSource, (24, 0), 0);
    s.components[v3].value = "PULSE(0 5 10u 20n 20n 40u 100u)".into();
    label(&mut s, v3, "+", "SIG");
    label(&mut s, v3, "-", "GND");
    // the signal's output resistance, then the two ways down
    let rs = s.add(Kind::Resistor, (34, 0), 1);
    s.components[rs].value = "100".into();
    label(&mut s, rs, "1", "SIG");
    label(&mut s, rs, "2", "H");
    // divider: R1 from H to D33, R2 from D33 to GND
    let r1 = s.add(Kind::Resistor, (44, 0), 1);
    s.components[r1].value = "1k".into();
    label(&mut s, r1, "1", "H");
    label(&mut s, r1, "2", "D33");
    let r2 = s.add(Kind::Resistor, (54, 0), 1);
    s.components[r2].value = "2k".into();
    label(&mut s, r2, "1", "D33");
    label(&mut s, r2, "2", "GND");
    // BSS138 shifter (pins: 1 = G, 3 = D, 2 = S): drain on H (5 V side), source on L (3.3 V side), gate on 3.3 V; pull-ups on both sides
    let q = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (66, 0), 0);
    label(&mut s, q, "1", "V33");
    label(&mut s, q, "3", "H");
    label(&mut s, q, "2", "L");
    let rh = s.add(Kind::Resistor, (78, 0), 1);
    s.components[rh].value = "10k".into();
    label(&mut s, rh, "1", "V5");
    label(&mut s, rh, "2", "H");
    let rl = s.add(Kind::Resistor, (88, 0), 1);
    s.components[rl].value = "10k".into();
    label(&mut s, rl, "1", "V33");
    label(&mut s, rl, "2", "L");
    std::fs::write(root.join("level_shift.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/uart_line.schjson: the serial frame of the letter 'A' (0x41, 9600 baud, 8N1) from a 5 V pin
/// (V1, PWL), 100 ohm output resistance (R1), a cable (R2 1k + C1 100p) down to the receiver's pin RX:
/// `cargo test -p app write_uart_example -- --ignored`
#[test]
#[ignore]
fn write_uart_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    // the frame: idle high, start bit (low), 8 data bits LSB first, stop bit (high)
    let bit_us = 1e6 / 9600.0;
    let t0 = 100.0;
    let mut levels = vec![0.0]; // start
    levels.extend((0..8).map(|i| if (0x41u32 >> i) & 1 == 1 { 5.0 } else { 0.0 }));
    levels.push(5.0); // stop
    let mut pwl = String::from("PWL(0 5");
    let mut prev = 5.0;
    for (k, lv) in levels.iter().enumerate() {
        let t = t0 + k as f64 * bit_us;
        if *lv != prev {
            pwl += &format!(" {:.3}u {prev} {:.3}u {lv}", t, t + 0.02);
            prev = *lv;
        }
    }
    pwl += ")";
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = pwl;
    label(&mut s, v1, "+", "TX");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "100".into();
    label(&mut s, r1, "1", "TX");
    label(&mut s, r1, "2", "LINE");
    let r2 = s.add(Kind::Resistor, (22, 0), 1);
    s.components[r2].value = "1k".into();
    label(&mut s, r2, "1", "LINE");
    label(&mut s, r2, "2", "RX");
    let c1 = s.add(Kind::Capacitor, (32, 0), 1);
    s.components[c1].value = "100p".into();
    label(&mut s, c1, "1", "RX");
    label(&mut s, c1, "2", "GND");
    std::fs::write(root.join("uart_line.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/datasheet_diode.schjson: 5 V -> R1 100 ohm (R_2512, so the resistor stays inside its own rating) ->
/// a 1N4148 (data sheet: 100 V, 0.2 A, 0.5 W), for the
/// data sheet lesson ("部品選びのヒント" and the rating check): `cargo test -p app write_datasheet_example -- --ignored`
#[test]
#[ignore]
fn write_datasheet_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "1N4148").unwrap();
    let pin = |name: &str| def.pins.iter().find(|p| p.name == name).unwrap().number.clone();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "100".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "VIN");
    label(&mut s, r1, "2", "A");
    let d1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (24, 0), 1);
    label(&mut s, d1, &pin("A"), "A");
    label(&mut s, d1, &pin("K"), "GND");
    std::fs::write(root.join("datasheet_diode.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/usb_speed.schjson: how a USB host tells the speed of a device. V1 = 3.3 V (the device's supply), R1 = the
/// 1.5k pull-up on D+ (a full-speed device; R2 = 100Meg on D- is "no pull-up"), R3 and R4 = the host's 15k pull-downs on D+ / D-:
/// `cargo test -p app write_usb_speed_example -- --ignored`
#[test]
#[ignore]
fn write_usb_speed_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "3.3".into();
    label(&mut s, v1, "+", "V33");
    label(&mut s, v1, "-", "GND");
    // the device: pull-ups (R1 on D+, R2 on D-)
    let r1 = s.add(Kind::Resistor, (14, 0), 1);
    s.components[r1].value = "1.5k".into();
    label(&mut s, r1, "1", "V33");
    label(&mut s, r1, "2", "DP");
    let r2 = s.add(Kind::Resistor, (26, 0), 1);
    s.components[r2].value = "100Meg".into();
    label(&mut s, r2, "1", "V33");
    label(&mut s, r2, "2", "DM");
    // the host: pull-downs (R3 on D+, R4 on D-)
    let r3 = s.add(Kind::Resistor, (38, 0), 1);
    s.components[r3].value = "15k".into();
    label(&mut s, r3, "1", "DP");
    label(&mut s, r3, "2", "GND");
    let r4 = s.add(Kind::Resistor, (50, 0), 1);
    s.components[r4].value = "15k".into();
    label(&mut s, r4, "1", "DM");
    label(&mut s, r4, "2", "GND");
    std::fs::write(root.join("usb_speed.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/usb_signal.schjson: a full-speed D+ driver (V1 0 - 3.3 V, 12 Mbit/s bits: 83 ns) behind R1 = 40 ohm,
/// a cable (C1 = 100 pF) and the ESD protection (C2 = 5 pF), seen at the receiver pin DP: `cargo test -p app write_usb_signal_example -- --ignored`
#[test]
#[ignore]
fn write_usb_signal_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PULSE(0 3.3 20n 1n 1n 82n 166n)".into();
    label(&mut s, v1, "+", "DRV");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "40".into();
    label(&mut s, r1, "1", "DRV");
    label(&mut s, r1, "2", "DP");
    let c1 = s.add(Kind::Capacitor, (24, 0), 1);
    s.components[c1].value = "100p".into();
    label(&mut s, c1, "1", "DP");
    label(&mut s, c1, "2", "GND");
    let c2 = s.add(Kind::Capacitor, (34, 0), 1);
    s.components[c2].value = "5p".into();
    label(&mut s, c2, "1", "DP");
    label(&mut s, c2, "2", "GND");
    std::fs::write(root.join("usb_signal.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/pwm_filter.schjson: an Arduino PWM pin (V1: 0 / 5 V, 490 Hz, 50 % duty) through an RC low-pass filter
/// (R1 10k, C1 1 uF) to an analog output OUT with the load R2 (1 Meg): `cargo test -p app write_pwm_example -- --ignored`
#[test]
#[ignore]
fn write_pwm_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PULSE(0 5 0 20n 20n 1.02m 2.04m)".into();
    label(&mut s, v1, "+", "PWM");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "PWM");
    label(&mut s, r1, "2", "OUT");
    let c1 = s.add(Kind::Capacitor, (24, 0), 1);
    s.components[c1].value = "1u".into();
    label(&mut s, c1, "1", "OUT");
    label(&mut s, c1, "2", "GND");
    let r2 = s.add(Kind::Resistor, (36, 0), 1);
    s.components[r2].value = "1Meg".into();
    label(&mut s, r2, "1", "OUT");
    label(&mut s, r2, "2", "GND");
    std::fs::write(root.join("pwm_filter.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/chatter_kickback.schjson: a 12 V solenoid (L1 100 mH + R1 100 ohm winding) switched by a contact SW1 that
/// closes at 1 ms and opens at 6 ms, bouncing 4 times within 1 ms each time (`Component::contact`, a relay's contact drawn as a push
/// button). Its state is read by a 5 V 74HC04 (U1) through a 15 k / 10 k divider (12 V → 4.8 V on IN). No flyback diode: each time
/// the contact opens, the coil drives COIL to about −3 kV (its current into the 25 k of the divider) and IN to about −1.2 kV, far below
/// U1's GND − 0.5 V; the learner adds a 1N4007 across the coil (cathode on COIL). The sheet opens with 10 ms of transient:
/// `cargo test -p app write_chatter_kickback_example -- --ignored`
#[test]
#[ignore]
fn write_chatter_kickback_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "V12");
    label(&mut s, v1, "-", "GND");
    let sw = find("SW_PUSH");
    let sw1 = s.add_custom(sw.symbol(), &sw.default_value(), &sw.footprint_name(), (14, 0), 0);
    s.components[sw1].contact = Some(sch_core::contact::ContactMotion { at: 1e-3, release: 6e-3, bounces: 4, span: 1e-3 });
    label(&mut s, sw1, "1", "V12");
    label(&mut s, sw1, "2", "COIL");
    let l1 = s.add(Kind::Inductor, (30, 0), 1);
    s.components[l1].value = "100m".into();
    label(&mut s, l1, "1", "COIL");
    label(&mut s, l1, "2", "WIND");
    let r1 = s.add(Kind::Resistor, (42, 0), 1);
    s.components[r1].value = "100".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "WIND");
    label(&mut s, r1, "2", "GND");
    let r2 = s.add(Kind::Resistor, (54, 0), 1);
    s.components[r2].value = "15k".into();
    label(&mut s, r2, "1", "COIL");
    label(&mut s, r2, "2", "IN");
    let r3 = s.add(Kind::Resistor, (66, 0), 1);
    s.components[r3].value = "10k".into();
    label(&mut s, r3, "1", "IN");
    label(&mut s, r3, "2", "GND");
    let v2 = s.add(Kind::VSource, (78, 0), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "VCC");
    label(&mut s, v2, "-", "GND");
    let ic = find("74HC04_DIP-14");
    let pin = |name: &str| ic.pins.iter().find(|p| p.name == name).unwrap().number.clone();
    let u1 = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (100, 0), 0);
    label(&mut s, u1, &pin("1A"), "IN");
    label(&mut s, u1, &pin("1Y"), "OUT");
    label(&mut s, u1, &pin("VCC"), "VCC");
    label(&mut s, u1, &pin("GND"), "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "10m".into(), tran_step: "1u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("chatter_kickback.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/button_bounce.schjson: a button that bounces. V1 is what the contact does (PWL: open = 5 V, closes at 1 ms,
/// bounces back and forth until 2.1 ms), R1 = 10k stands for the pull-up, C1 = the debounce capacitor on the input pin IN (1 nF = hardly any):
/// `cargo test -p app write_bounce_example -- --ignored`
#[test]
#[ignore]
fn write_bounce_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PWL(0 5 1m 5 1.001m 0 1.1m 0 1.101m 5 1.25m 5 1.251m 0 1.4m 0 1.401m 5 1.6m 5 1.601m 0 1.8m 0 1.801m 5 2.1m 5 2.101m 0 6m 0)".into();
    label(&mut s, v1, "+", "CONTACT");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (14, 0), 1);
    s.components[r1].value = "10k".into();
    label(&mut s, r1, "1", "CONTACT");
    label(&mut s, r1, "2", "IN");
    let c1 = s.add(Kind::Capacitor, (28, 0), 1);
    s.components[c1].value = "1n".into();
    label(&mut s, c1, "1", "IN");
    label(&mut s, c1, "2", "GND");
    std::fs::write(root.join("button_bounce.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/uln2803a_model.schjson: the same relay-coil load (120 ohm from 12 V) switched by the library ULN2803A (U1, the
/// packaged equivalent model, a reference) and by a hand-built equivalent of one channel: R3 2.7k input, R4 7.2k and R5 3k turn-off resistors,
/// two 2N3904 as a Darlington (Q1, Q2), the clamp diode D1 and R6 = 0.01 ohm in Q2's emitter (the learner raises it to about 1.5 ohm). Both are
/// driven from the same 5 V (V2). `cargo test -p app write_uln2803a_example -- --ignored`
#[test]
#[ignore]
fn write_uln2803a_example() {
    let root = examples_dir();
    let (uln, npn) = (library_part("ULN2803A"), library_part("2N3904"));
    let pin = |def: &part_lib::PartDef, name: &str| def.pins.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("pin {name}")).number.clone();
    let mut s = sch_core::Schematic::default();
    // a short wire out of the pin on the side of the symbol the pin belongs to (a tall symbol: the offset alone would point sideways pins up)
    let label = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap_or_else(|| panic!("pin {pin}"));
        let side = s.components[idx].custom.as_ref().and_then(|c| c.pins.iter().find(|p| p.number == pin)).map(|p| p.side);
        let end = match side {
            Some(sch_core::PinSide::Left) => (pt.0 - 3, pt.1),
            Some(sch_core::PinSide::Right) => (pt.0 + 3, pt.1),
            Some(sch_core::PinSide::Top) => (pt.0, pt.1 - 3),
            Some(sch_core::PinSide::Bottom) => (pt.0, pt.1 + 3),
            None => {
                let c = s.components[idx].pos;
                let (dx, dy) = (pt.0 - c.0, pt.1 - c.1);
                if dx.abs() >= dy.abs() { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * dy.signum()) }
            }
        };
        s.wires.push(Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    // sources: 12 V supply (also the relay supply), 5 V from a microcontroller pin
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (12, 0), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "IN");
    label(&mut s, v2, "-", "GND");
    // the packaged part (reference): IN1 -> OUT1, unused inputs on GND, unused outputs named
    let u1 = s.add_custom(uln.symbol(), &uln.default_value(), &uln.footprint_name(), (36, 14), 0);
    label(&mut s, u1, &pin(&uln, "IN1"), "IN");
    for i in 2..=8 {
        label(&mut s, u1, &pin(&uln, &format!("IN{i}")), "GND");
        label(&mut s, u1, &pin(&uln, &format!("OUT{i}")), &format!("NC{i}"));
    }
    label(&mut s, u1, &pin(&uln, "GND"), "GND");
    label(&mut s, u1, &pin(&uln, "COM"), "VCC");
    label(&mut s, u1, &pin(&uln, "OUT1"), "OUTA");
    let r1 = s.add(Kind::Resistor, (70, 0), 1);
    s.components[r1].value = "120".into();
    // a relay coil is not a chip resistor: a name the rating check does not know, so that the coil's 1 W is not "over the limit"
    s.components[r1].footprint = "Relay_coil".into();
    label(&mut s, r1, "1", "VCC");
    label(&mut s, r1, "2", "OUTA");
    // the hand-built channel
    let two = |s: &mut sch_core::Schematic, x: i32, value: &str, a: &str, b: &str| {
        let r = s.add(Kind::Resistor, (x, 54), 1);
        s.components[r].value = value.into();
        label(s, r, "1", a);
        label(s, r, "2", b);
        r
    };
    let r2 = two(&mut s, 98, "120", "VCC", "OUTB");
    s.components[r2].footprint = "Relay_coil".into();
    two(&mut s, 0, "2.7k", "IN", "B1");
    two(&mut s, 12, "7.2k", "B1", "GND");
    two(&mut s, 50, "3k", "E1", "GND");
    // 1.5 ohm at 320 mA is 0.15 W: a 1206 (0.25 W), not the default 0805 (0.125 W)
    let r6 = two(&mut s, 80, "0.01", "QE", "GND");
    s.components[r6].footprint = "R_1206".into();
    let q1 = s.add_custom(npn.symbol(), &npn.default_value(), &npn.footprint_name(), (30, 56), 0);
    label(&mut s, q1, &pin(&npn, "B"), "B1");
    label(&mut s, q1, &pin(&npn, "C"), "OUTB");
    label(&mut s, q1, &pin(&npn, "E"), "E1");
    let q2 = s.add_custom(npn.symbol(), &npn.default_value(), &npn.footprint_name(), (62, 56), 0);
    label(&mut s, q2, &pin(&npn, "B"), "E1");
    label(&mut s, q2, &pin(&npn, "C"), "OUTB");
    label(&mut s, q2, &pin(&npn, "E"), "QE");
    let d1 = s.add(Kind::Diode, (110, 54), 1);
    s.components[d1].value = "1N4007".into();
    label(&mut s, d1, "A", "OUTB");
    label(&mut s, d1, "K", "VCC");
    std::fs::write(root.join("uln2803a_model.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/motor_drv8833.schjson: a DC motor (4 Ohm and 1 mH) on the TI DRV8833's bridge A from 6 V, driven
/// forward (0 to 2 ms), braked (2 to 3 ms, both inputs high), reversed (3 to 5 ms) and let coast (5 to 6 ms) by two PULSE
/// sources. AISEN goes to GND through 0.2 Ohm, so the chopping holds the current near 1 A (6 V / 4.36 Ohm would be 1.4 A). The
/// data sheet's capacitors on VM, VINT and VCP. 6 ms of transient at 200 ns:
/// `cargo test -p app write_motor_drv8833_example -- --ignored`
#[test]
#[ignore]
fn write_motor_drv8833_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    for (x, value, net) in [(0, "6", "VM"), (15, "3.3", "3V3"), (30, "PULSE(0 3.3 0 1u 1u 3m 6m)", "AIN1"), (45, "PULSE(0 3.3 2m 1u 1u 3m 6m)", "AIN2")] {
        let v = s.add(Kind::VSource, (x, 0), 0);
        s.components[v].value = value.into();
        label(&mut s, v, "+", net);
        label(&mut s, v, "-", "GND");
    }
    let ic = find("DRV8833_HTSSOP-16");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (85, 0), 0);
    let nets = [("1", "3V3"), ("2", "OUT1"), ("3", "SENSE"), ("4", "OUT2"), ("6", "GND"), ("9", "GND"), ("10", "GND"), ("11", "VCP"), ("12", "VM"), ("13", "GND"), ("14", "VINT"), ("15", "AIN2"), ("16", "AIN1")];
    for (pin, net) in nets {
        label(&mut s, u, pin, net);
    }
    for (x, y, value, a, b) in [(110, 30, "10u", "VM", "GND"), (125, 30, "2.2u", "VINT", "GND"), (140, 30, "10n", "VCP", "VM")] {
        let c = s.add(Kind::Capacitor, (x, y), 1);
        s.components[c].value = value.into();
        label(&mut s, c, "1", a);
        label(&mut s, c, "2", b);
    }
    let rs = s.add(Kind::Resistor, (85, 35), 1);
    s.components[rs].value = "0.2".into();
    label(&mut s, rs, "1", "SENSE");
    label(&mut s, rs, "2", "GND");
    let rm = s.add(Kind::Resistor, (125, -10), 0);
    s.components[rm].value = "4".into();
    label(&mut s, rm, "1", "OUT1");
    label(&mut s, rm, "2", "M");
    let lm = s.add(Kind::Inductor, (145, -10), 0);
    s.components[lm].value = "1m".into();
    label(&mut s, lm, "1", "M");
    label(&mut s, lm, "2", "OUT2");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "6m".into(), tran_step: "200n".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("motor_drv8833.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/triac_lamp.schjson: a 100 Ohm lamp on 100 V AC (141 V peak, 50 Hz) switched by a BT136-600E, whose
/// gate a MOC3021M fires through 360 Ohm from MT2 (the data sheet's basic driver circuit, 330 Ohm from the gate to MT1). The LED
/// gets 17 mA through 220 Ohm from a 5 V pulse from 2 to 32 ms (a microcontroller's pin). The AC side has its own reference (N),
/// apart from the LED's GND. 60 ms of transient at 20 us:
/// `cargo test -p app write_triac_lamp_example -- --ignored`
#[test]
#[ignore]
fn write_triac_lamp_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let vled = s.add(Kind::VSource, (0, 0), 0);
    s.components[vled].value = "PULSE(0 5 2m 1u 1u 30m 100m)".into();
    label(&mut s, vled, "+", "PIN");
    label(&mut s, vled, "-", "GND");
    let rled = s.add(Kind::Resistor, (15, -10), 0);
    s.components[rled].value = "220".into();
    label(&mut s, rled, "1", "PIN");
    label(&mut s, rled, "2", "LED");
    let opto = find("MOC3021M_DIP-6");
    let u = s.add_custom(opto.symbol(), &opto.default_value(), &opto.footprint_name(), (40, 0), 0);
    for (pin, net) in [("1", "LED"), ("2", "GND"), ("4", "GATE"), ("6", "DRV")] {
        label(&mut s, u, pin, net);
    }
    let rg = s.add(Kind::Resistor, (65, -15), 1);
    s.components[rg].value = "360".into();
    label(&mut s, rg, "1", "T2");
    label(&mut s, rg, "2", "DRV");
    let rgk = s.add(Kind::Resistor, (65, 15), 1);
    s.components[rgk].value = "330".into();
    label(&mut s, rgk, "1", "GATE");
    label(&mut s, rgk, "2", "N");
    let triac = find("BT136-600E_TO-220");
    let q = s.add_custom(triac.symbol(), &triac.default_value(), &triac.footprint_name(), (85, 0), 0);
    for (pin, net) in [("1", "N"), ("2", "T2"), ("3", "GATE")] {
        label(&mut s, q, pin, net);
    }
    let lamp = s.add(Kind::Resistor, (100, -20), 1);
    s.components[lamp].value = "100".into();
    label(&mut s, lamp, "1", "AC");
    label(&mut s, lamp, "2", "T2");
    let vac = s.add(Kind::VSource, (120, 0), 0);
    s.components[vac].value = "SIN(0 141 50)".into();
    label(&mut s, vac, "+", "AC");
    label(&mut s, vac, "-", "N");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "60m".into(), tran_step: "20u".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("triac_lamp.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/reset_max809.schjson: a 5 V supply that comes up, sags to 4.2 V for 50 ms and comes back, watched by a
/// MAX809M (4.38 V). 1.2 s of transient:
/// `cargo test -p app write_reset_max809_example -- --ignored`
#[test]
#[ignore]
fn write_reset_max809_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 10), 0);
    s.components[v1].value = "PWL(0 0 50m 5 600m 5 610m 4.2 660m 4.2 670m 5)".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let p = part_lib::supervisor::bundled_parts().iter().find(|p| p.name == "MAX809M").unwrap();
    let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), (24, 10), 0);
    for (pin, net) in [("3", "VCC"), ("2", "RESET"), ("1", "GND")] {
        label(&mut s, u, pin, net);
    }
    // the microcontroller's reset pin: its pull-up
    let r = s.add(Kind::Resistor, (44, 10), 0);
    s.components[r].value = "50k".into();
    label(&mut s, r, "1", "VCC");
    label(&mut s, r, "2", "RESET");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "1.2".into(), tran_step: "1m".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("reset_max809.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/relay_srd.schjson: a 3.3 V pin turns the coil of an SRD-05VDC-SL-C on through a PN2222A, its contact
/// moves 12 V from one lamp (an LED with a resistor) to the other. 60 ms of transient:
/// `cargo test -p app write_relay_srd_example -- --ignored`
#[test]
#[ignore]
fn write_relay_srd_example() {
    let root = examples_dir();
    let lib = |name: &str| -> part_lib::PartDef { part_lib::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).ok()).find(|p| p.name == name).unwrap() };
    let mut s = sch_core::Schematic::default();
    for (y, value, net) in [(0, "5", "V5"), (16, "PULSE(0 3.3 5m 1u 1u 30m 100m)", "PIN"), (32, "12", "V12")] {
        let v = s.add(Kind::VSource, (0, y), 0);
        s.components[v].value = value.into();
        label(&mut s, v, "+", net);
        label(&mut s, v, "-", "GND");
    }
    let relay = part_lib::relay::bundled_parts().iter().find(|p| p.name == "SRD-05VDC-SL-C").unwrap();
    let k = s.add_custom(relay.symbol(), &relay.default_value(), &relay.footprint_name(), (50, 8), 0);
    for (pin, net) in [("2", "V5"), ("5", "COIL"), ("1", "V12"), ("3", "ON"), ("4", "OFF")] {
        label(&mut s, k, pin, net);
    }
    let q = lib("PN2222A");
    let q1 = s.add_custom(q.symbol(), &q.default_value(), &q.footprint_name(), (30, 24), 0);
    for (name, net) in [("B", "BASE"), ("C", "COIL"), ("E", "GND")] {
        let pin = q.pins.iter().find(|p| p.name == name).unwrap().number.clone();
        label(&mut s, q1, &pin, net);
    }
    let d = lib("1N4007");
    let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (30, 0), 0);
    label(&mut s, d1, "A", "COIL");
    label(&mut s, d1, "K", "V5");
    let rb = s.add(Kind::Resistor, (16, 24), 0);
    s.components[rb].value = "330".into();
    label(&mut s, rb, "1", "PIN");
    label(&mut s, rb, "2", "BASE");
    for (y, from, mid) in [(0, "ON", "LED1"), (20, "OFF", "LED2")] {
        let r = s.add(Kind::Resistor, (72, y), 0);
        s.components[r].value = "1k".into();
        s.components[r].footprint = "R_Axial_10.16".into();
        label(&mut s, r, "1", from);
        label(&mut s, r, "2", mid);
        let l = s.add(Kind::Led, (92, y), 0);
        label(&mut s, l, "A", mid);
        label(&mut s, l, "K", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "60m".into(), tran_step: "100u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("relay_srd.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/pot_dimmer.schjson: a potentiometer (VR1 10k, ends on 5 V and GND, knob at 30 %) sets the base of an
/// emitter follower (Q1) that drives a LED through R1 150 ohm. The wiper only feeds the base current (under 0.1 mA), so the pot
/// stays a divider; turning it moves the LED's current from 0 to about 16 mA: `cargo test -p app write_pot_dimmer_example -- --ignored`
#[test]
#[ignore]
fn write_pot_dimmer_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let vr = s.add(Kind::Pot, (12, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label(&mut s, vr, "1", "VCC");
    label(&mut s, vr, "2", "W");
    label(&mut s, vr, "3", "GND");
    let q1 = s.add(Kind::Npn, (24, 0), 0);
    label(&mut s, q1, "B", "W");
    label(&mut s, q1, "C", "VCC");
    label(&mut s, q1, "E", "E");
    let r1 = s.add(Kind::Resistor, (32, 4), 1);
    s.components[r1].value = "150".into();
    label(&mut s, r1, "1", "E");
    label(&mut s, r1, "2", "LED");
    let d1 = s.add(Kind::Led, (32, 12), 1);
    label(&mut s, d1, "A", "LED");
    label(&mut s, d1, "K", "GND");
    std::fs::write(root.join("pot_dimmer.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/buzzer_button.schjson (the buzzer's sound on the breadboard, B6 ②): a push button SW1 from 5 V to the
/// buzzer BZ1's + (net S), its − on ground: `cargo test -p app write_buzzer_button_example -- --ignored`
#[test]
#[ignore]
fn write_buzzer_button_example() {
    let root = examples_dir();
    let (mut s, place) = live_base();
    let sw = place(&mut s, "SW_PUSH", (20, 0));
    side_label(&mut s, sw, "1", "VCC");
    side_label(&mut s, sw, "2", "S");
    let bz = place(&mut s, "BUZZER_5V", (40, 4));
    side_label(&mut s, bz, "1", "S");
    side_label(&mut s, bz, "2", "GND");
    std::fs::write(root.join("buzzer_button.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}
