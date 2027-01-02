//! The samples of the chips on a bus or on their own (I2C, SPI, one wire, the classic ICs), with their sketches.

use super::*;

/// `chip` with the labels in the order of `pins` (by name or number).
fn chip_listed(s: &mut sch_core::Schematic, p: &part_lib::PartDef, at: (i32, i32), pins: &[(&str, &str)]) -> String {
    let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 0);
    for (name, net) in pins {
        let n = p.pins.iter().find(|q| q.name == *name || q.number == *name).unwrap_or_else(|| panic!("{} {name}", p.name)).number.clone();
        label_ic(s, u, &n, net);
    }
    // the pins left open on purpose
    for (n, _) in s.components[u].pins() {
        if !pins.iter().any(|(q, _)| *q == n || p.pins.iter().any(|d| d.number == n && d.name == *q)) {
            s.no_connects.push((s.components[u].refdes.clone(), n));
        }
    }
    s.components[u].refdes.clone()
}

/// The running light of the textbooks on a 9 V battery: an LMC555 (about 14 Hz) clocks a CD4017B, whose Q4 goes back to RESET, so that four
/// LEDs light one after the other; and a TL494 whose two outputs work in turn at 5 kHz, their width set by the voltage on DTC.
/// `cargo test -p app write_classic_ic_examples -- --ignored`
#[test]
#[ignore]
fn write_classic_ic_examples() {
    let mut s = sch_core::Schematic::default();
    two(&mut s, Kind::VSource, "9", (-45, 0), ("+", "9V"), ("-", "GND"));
    chip_listed(&mut s, &library_part("LMC555"), (-10, 0), &[("8", "9V"), ("4", "9V"), ("1", "GND"), ("5", "CONT"), ("7", "DIS"), ("6", "CAP"), ("2", "CAP"), ("3", "CLK")]);
    two(&mut s, Kind::Resistor, "10k", (-15, 25), ("1", "9V"), ("2", "DIS"));
    two(&mut s, Kind::Resistor, "47k", (10, 25), ("1", "DIS"), ("2", "CAP"));
    two(&mut s, Kind::Capacitor, "1u", (35, 25), ("1", "CAP"), ("2", "GND"));
    two(&mut s, Kind::Capacitor, "10n", (-40, 25), ("1", "CONT"), ("2", "GND"));
    chip_listed(&mut s, &library_part("CD4017B"), (30, 0), &[("16", "9V"), ("8", "GND"), ("14", "CLK"), ("13", "GND"), ("15", "Q4"), ("3", "Q0"), ("2", "Q1"), ("4", "Q2"), ("7", "Q3"), ("10", "Q4")]);
    for k in 0..4 {
        let y = -15 + 10 * k;
        two(&mut s, Kind::Resistor, "1k", (65, y), ("1", &format!("Q{k}")), ("2", &format!("L{k}")));
        two(&mut s, Kind::Led, "", (90, y), ("A", &format!("L{k}")), ("K", "GND"));
    }
    save(&s, "led_chaser_4017.schjson", tran("0.6", "0.5m"));

    let mut s = sch_core::Schematic::default();
    two(&mut s, Kind::VSource, "PWL(0 0 50u 12)", (-50, 0), ("+", "12V"), ("-", "GND"));
    two(&mut s, Kind::VSource, "PWL(0 0 0.5m 0 3m 2.8)", (-50, 25), ("+", "DTC"), ("-", "GND"));
    chip_listed(&mut s, &library_part("TL494"), (0, 0), &[("12", "12V"), ("7", "GND"), ("1", "GND"), ("16", "GND"), ("2", "REF"), ("15", "REF"), ("14", "REF"), ("13", "REF"), ("4", "DTC"), ("5", "CT"), ("6", "RT"), ("8", "OUT1"), ("11", "OUT2"), ("9", "GND"), ("10", "GND")]);
    two(&mut s, Kind::Resistor, "12k", (-25, 30), ("1", "RT"), ("2", "GND"));
    two(&mut s, Kind::Capacitor, "10n", (0, 30), ("1", "CT"), ("2", "GND"));
    two(&mut s, Kind::Resistor, "1k", (40, -5), ("1", "12V"), ("2", "OUT1"));
    two(&mut s, Kind::Resistor, "1k", (40, 10), ("1", "12V"), ("2", "OUT2"));
    save(&s, "tl494_pwm.schjson", tran("3m", "2u"));
}

/// The sketch of the EEPROM sample: how often the chip was started, kept in a 24LC256 (avr-sim's tests/firmware/boot_count.ino).
pub const BOOT_COUNT_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/boot_count.ino");

/// The EEPROM sample: a bare ATmega328P-PU on 5 V with its crystal, and a 24LC256 on its I2C bus that keeps the count of the starts; the LED
/// on D13 blinks that many times. The real instructions run. `cargo test -p app write_eeprom_boot_count_example -- --ignored`
#[test]
#[ignore]
fn write_eeprom_boot_count_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (-50, 0), 0);
    s.components[v1].value = "5".into();
    label_pin(&mut s, v1, "+", "5V");
    label_pin(&mut s, v1, "-", "GND");
    let u1 = chip_listed(&mut s, &library_part("ATMEGA328P-PU"), (0, 0), &[("7", "5V"), ("20", "5V"), ("8", "GND"), ("22", "GND"), ("1", "RESET"), ("9", "X1"), ("10", "X2"), ("19", "OUT"), ("27", "SDA"), ("28", "SCL")]);
    chip_listed(&mut s, &library_part("24LC256-I/P"), (55, -5), &[("8", "5V"), ("4", "GND"), ("1", "GND"), ("2", "GND"), ("3", "GND"), ("7", "GND"), ("5", "SDA"), ("6", "SCL")]);
    let x = part_lib::crystal::bundled_parts().iter().find(|p| p.name.starts_with("HC49US-16")).unwrap();
    let y = s.add_custom(x.symbol(), &x.default_value(), &x.footprint_name(), (-5, 65), 0);
    label_pin(&mut s, y, "1", "X1");
    label_pin(&mut s, y, "2", "X2");
    for (value, at, a, b) in [("10k", (-50, 30), "5V", "RESET"), ("4.7k", (55, 20), "5V", "SDA"), ("4.7k", (55, 30), "5V", "SCL"), ("330", (55, 40), "OUT", "LEDA")] {
        let r = s.add(Kind::Resistor, at, 0);
        s.components[r].value = value.into();
        label_pin(&mut s, r, "1", a);
        label_pin(&mut s, r, "2", b);
    }
    let d = s.add(Kind::Led, (80, 40), 0);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    for (value, at, a) in [("100n", (-50, 45), "5V"), ("22p", (-20, 45), "X1"), ("22p", (10, 45), "X2")] {
        let c = s.add(Kind::Capacitor, at, 0);
        s.components[c].value = value.into();
        label_pin(&mut s, c, "1", a);
        label_pin(&mut s, c, "2", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings {
        sketches: [(u1.clone(), BOOT_COUNT_SKETCH.to_string())].into_iter().collect(),
        sketch_real: [u1].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("eeprom_boot_count.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketches of the samples with a part on the I2C bus (avr-sim's tests/firmware), and of the stepping motor.
pub const IO_EXPANDER_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/io_expander.ino");

pub const CLOCK_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/clock.ino");

pub const STEPPER_SKETCH: &str = "// 28BYJ-48 (小さいステッピングモーター) を ULN2003A で回します。
// D8〜D11 を順に High にすると、コイルに順に電流が流れて 1 歩ずつ回ります。A0 のボリュームで速さが変わります
int pins[] = {8, 9, 10, 11};
int stepNo = 0;

// 8 つの段の表: どのコイルを入れるか (下の桁から D8、D9、D10、D11)
int table[] = {1, 3, 2, 6, 4, 12, 8, 9};

void setup() {
  for (int i = 0; i < 4; i++) {
    pinMode(pins[i], OUTPUT);
  }
}

void loop() {
  int coils = table[stepNo];
  for (int i = 0; i < 4; i++) {
    digitalWrite(pins[i], coils % 2);   // いちばん下の桁を見て
    coils = coils / 2;                  // 1 桁ずらす
  }
  stepNo = stepNo + 1;
  if (stepNo == 8) stepNo = 0;
  delay(map(analogRead(A0), 0, 1023, 2, 200));
}
";

/// The samples of the I2C parts and the stepping motor, each with an Arduino Nano: a port expander MCP23017 (four LEDs and a button on it), a
/// clock DS1307 with its crystal and battery, and a 28BYJ-48 behind a ULN2003A; and the LM2577 boosting 5 V to 12 V.
/// `cargo test -p app write_bus_part_examples -- --ignored`
#[test]
#[ignore]
fn write_bus_part_examples() {
    let sketch = |u: &str, text: &str, real: bool| crate::schematic::SheetSettings {
        sketches: [(u.to_string(), text.to_string())].into_iter().collect(),
        sketch_real: real.then(|| u.to_string()).into_iter().collect(),
        ..Default::default()
    };
    let nano = library_part("ARDUINO_NANO");

    // the port expander
    let mut s = sch_core::Schematic::default();
    let u = chip_listed(&mut s, &nano, (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    chip_listed(
        &mut s,
        &library_part("MCP23017-E/SP"),
        (65, 0),
        &[("VDD", "5V"), ("VSS", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("RESET", "5V"), ("A0", "GND"), ("A1", "GND"), ("A2", "GND"), ("GPA0", "Q0"), ("GPA1", "Q1"), ("GPA2", "Q2"), ("GPA3", "Q3"), ("GPB0", "BTN")],
    );
    for k in 0..4 {
        let y = -20 + 10 * k;
        two(&mut s, Kind::Resistor, "330", (105, y), ("1", &format!("Q{k}")), ("2", &format!("L{k}")));
        two(&mut s, Kind::Led, "", (130, y), ("A", &format!("L{k}")), ("K", "GND"));
    }
    chip_listed(&mut s, &library_part("SW_PUSH"), (110, 25), &[("1", "BTN"), ("2", "GND")]);
    two(&mut s, Kind::Resistor, "4.7k", (0, 40), ("1", "5V"), ("2", "SDA"));
    two(&mut s, Kind::Resistor, "4.7k", (0, 50), ("1", "5V"), ("2", "SCL"));
    two(&mut s, Kind::Capacitor, "100n", (65, 40), ("1", "5V"), ("2", "GND"));
    save(&s, "io_expander_mcp23017.schjson", sketch(&u, IO_EXPANDER_SKETCH, true));

    // the clock
    let mut s = sch_core::Schematic::default();
    let u = chip_listed(&mut s, &nano, (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL"), ("D13", "OUT")]);
    chip_listed(&mut s, &library_part("DS1307"), (65, 0), &[("VCC", "5V"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("X1", "X1"), ("X2", "X2"), ("VBAT", "BAT")]);
    let x = part_lib::crystal::bundled_parts().iter().find(|p| p.name == "C-001R" || p.name.starts_with("C-001R 32.768")).unwrap_or_else(|| panic!("{:?}", part_lib::crystal::bundled_parts().iter().map(|p| &p.name).collect::<Vec<_>>()));
    chip_listed(&mut s, x, (65, 25), &[("1", "X1"), ("2", "X2")]);
    chip_listed(&mut s, &library_part("CR2032"), (100, 0), &[("+", "BAT"), ("-", "GND")]);
    two(&mut s, Kind::Resistor, "330", (100, 25), ("1", "OUT"), ("2", "LEDA"));
    two(&mut s, Kind::Led, "", (125, 25), ("A", "LEDA"), ("K", "GND"));
    two(&mut s, Kind::Resistor, "4.7k", (0, 40), ("1", "5V"), ("2", "SDA"));
    two(&mut s, Kind::Resistor, "4.7k", (0, 50), ("1", "5V"), ("2", "SCL"));
    two(&mut s, Kind::Capacitor, "100n", (65, 40), ("1", "5V"), ("2", "GND"));
    save(&s, "clock_ds1307.schjson", sketch(&u, CLOCK_SKETCH, true));

    // the stepping motor
    let mut s = sch_core::Schematic::default();
    let u = chip_listed(&mut s, &nano, (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A0", "KNOB"), ("D8", "IN1"), ("D9", "IN2"), ("D10", "IN3"), ("D11", "IN4")]);
    chip_listed(
        &mut s,
        &library_part("ULN2003A"),
        (60, 0),
        &[("IN1", "IN1"), ("IN2", "IN2"), ("IN3", "IN3"), ("IN4", "IN4"), ("OUT1", "BLUE"), ("OUT2", "PINK"), ("OUT3", "YELLOW"), ("OUT4", "ORANGE"), ("E", "GND"), ("COM", "VM")],
    );
    chip_listed(&mut s, &library_part("28BYJ-48"), (105, 0), &[("BLUE", "BLUE"), ("PINK", "PINK"), ("YELLOW", "YELLOW"), ("ORANGE", "ORANGE"), ("RED", "VM")]);
    two(&mut s, Kind::VSource, "5", (105, 30), ("+", "VM"), ("-", "GND"));
    two(&mut s, Kind::Capacitor, "100u", (60, 35), ("1", "VM"), ("2", "GND"));
    let vr = s.add(Kind::Pot, (0, 45), 1);
    s.components[vr].value = "10k POS=80".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    save(&s, "stepper_28byj48.schjson", sketch(&u, STEPPER_SKETCH, false));

    // the boost converter: the data sheet's typical application (the start is quick with a smaller output capacitor)
    let mut s = sch_core::Schematic::default();
    two(&mut s, Kind::VSource, "5", (-50, 0), ("+", "VIN"), ("-", "GND"));
    two(&mut s, Kind::Capacitor, "100u", (-50, 20), ("1", "VIN"), ("2", "GND"));
    chip_listed(&mut s, &library_part("LM2577T-ADJ"), (0, 0), &[("VIN", "VIN"), ("COMP", "COMP"), ("SWITCH", "SW"), ("FB", "FB"), ("GND", "GND")]);
    two(&mut s, Kind::Inductor, "100u", (0, -25), ("1", "VIN"), ("2", "SW"));
    chip_listed(&mut s, &library_part("1N5822"), (35, -10), &[("A", "SW"), ("K", "VOUT")]);
    two(&mut s, Kind::Resistor, "17.4k", (35, 10), ("1", "VOUT"), ("2", "FB"));
    two(&mut s, Kind::Resistor, "2k", (35, 25), ("1", "FB"), ("2", "GND"));
    two(&mut s, Kind::Resistor, "2.2k", (-10, 25), ("1", "COMP"), ("2", "CZ"));
    two(&mut s, Kind::Capacitor, "33n", (-10, 40), ("1", "CZ"), ("2", "GND"));
    two(&mut s, Kind::Capacitor, "220u", (70, 0), ("1", "VOUT"), ("2", "GND"));
    let load = two(&mut s, Kind::Resistor, "150", (70, 20), ("1", "VOUT"), ("2", "GND"));
    s.components[load].footprint = "R_2512".into();
    save(&s, "boost_lm2577.schjson", crate::schematic::SheetSettings { tran_stop: "15m".into(), tran_step: "1u".into(), tran_uic: true, ..Default::default() });
}

/// The sketches of the I2C sensor samples (run by avr-sim's and the live view's tests as well).
pub const WEATHER_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/weather.ino");

pub const POWER_METER_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/power_meter.ino");

pub const SERVO_BOARD_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/servo_board.ino");

/// The samples of the sensors and amplifiers of 2026-12-31: on a Nano's I2C the BME280 and the BH1750 (at 3.3 V), the INA219 measuring a load,
/// and the PCA9685 turning two servos and dimming an LED; an infrared remote's burst heard by a TSOP38238; a strain gauge's bridge read by an
/// INA128; and the LM1875 driving 8 ohm. `cargo test -p app write_sensor_and_amp_examples -- --ignored`
#[test]
#[ignore]
fn write_sensor_and_amp_examples() {

    // the weather: both sensors on the Nano's 3.3 V
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("3V3", "3V3"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    chip(&mut s, "BME280", (65, -10), &[("VDD", "3V3"), ("VDDIO", "3V3"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("SDO", "GND"), ("CSB", "3V3")]);
    chip(&mut s, "BH1750FVI-TR", (65, 25), &[("VCC", "3V3"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("ADDR", "GND"), ("DVI", "DVI"), ("LUX", "LUX")]);
    let light = v(&mut s, "0.3", (105, 25), "LUX", "GND");
    s.components[light].sim_only = true;
    r(&mut s, "1k", (105, 0), "3V3", "DVI");
    c(&mut s, "1u", (105, 10), "DVI", "GND");
    r(&mut s, "4.7k", (0, 40), "3V3", "SDA");
    r(&mut s, "4.7k", (0, 50), "3V3", "SCL");
    c(&mut s, "100n", (65, 45), "3V3", "GND");
    c(&mut s, "100n", (65, 55), "3V3", "GND");
    save(&s, "weather_bme280.schjson", real(&u, WEATHER_SKETCH));

    // the power meter: a bench supply through 0.1 ohm into a load
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    chip(&mut s, "INA219AIDR", (65, 0), &[("VS", "5V"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("A0", "GND"), ("A1", "GND"), ("IN+", "SUP"), ("IN-", "LOAD")]);
    v(&mut s, "12", (105, 0), "SUP", "GND");
    let shunt = r(&mut s, "0.1", (105, 20), "SUP", "LOAD");
    let load = r(&mut s, "220", (105, 30), "LOAD", "GND");
    s.components[shunt].footprint = "R_2512".into();
    s.components[load].footprint = "R_2512".into();
    r(&mut s, "4.7k", (0, 40), "5V", "SDA");
    r(&mut s, "4.7k", (0, 50), "5V", "SCL");
    c(&mut s, "100n", (65, 40), "5V", "GND");
    save(&s, "power_meter_ina219.schjson", real(&u, POWER_METER_SKETCH));

    // the servo board
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    let mut pins = vec![("VDD", "5V"), ("VSS", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("OE", "GND"), ("EXTCLK", "GND"), ("LED0", "SIG0"), ("LED1", "SIG1"), ("LED15", "LIGHT")];
    pins.extend(["A0", "A1", "A2", "A3", "A4", "A5"].map(|a| (a, "GND")));
    chip(&mut s, "PCA9685PW", (65, 0), &pins);
    chip(&mut s, "MICRO_SERVO", (115, -20), &[("1", "GND"), ("2", "VM"), ("3", "SIG0")]);
    chip(&mut s, "MICRO_SERVO", (115, 5), &[("1", "GND"), ("2", "VM"), ("3", "SIG1")]);
    v(&mut s, "5", (145, -10), "VM", "GND");
    let bulk = c(&mut s, "470u", (145, 10), "VM", "GND");
    s.components[bulk].footprint = "CP_Radial_D10.0mm_P5.00mm".into();
    r(&mut s, "330", (110, 30), "LIGHT", "LEDA");
    two(&mut s, Kind::Led, "", (135, 30), ("A", "LEDA"), ("K", "GND"));
    r(&mut s, "4.7k", (0, 40), "5V", "SDA");
    r(&mut s, "4.7k", (0, 50), "5V", "SCL");
    c(&mut s, "100n", (65, 45), "5V", "GND");
    save(&s, "servo_board_pca9685.schjson", real(&u, SERVO_BOARD_SKETCH));

    // the remote control: 38 kHz and the code in two transistors one above the other; RS turns the LED's 100 mA into its light four metres off (40 mW/sr at least)
    let mut s = sch_core::Schematic::default();
    v(&mut s, "5", (-40, 0), "5V", "GND");
    v(&mut s, "PULSE(0 5 0 0.2u 0.2u 8.5u 26.316u)", (-40, 20), "CARRIER", "GND");
    v(&mut s, "PULSE(0 5 0.5m 1u 1u 0.6m 1.2m)", (-40, 40), "CODE", "GND");
    let rl = r(&mut s, "39", (0, -20), "5V", "LA");
    s.components[rl].footprint = "R_1206".into();
    chip(&mut s, "TSAL6200", (25, -20), &[("A", "LA"), ("K", "LK")]);
    r(&mut s, "1k", (0, 0), "CARRIER", "B1");
    chip(&mut s, "PN2222A", (25, 0), &[("B", "B1"), ("C", "LK"), ("E", "MID")]);
    r(&mut s, "1k", (0, 20), "CODE", "B2");
    chip(&mut s, "PN2222A", (25, 20), &[("B", "B2"), ("C", "MID"), ("E", "IR")]);
    let rs = r(&mut s, "0.025", (25, 40), "IR", "GND");
    s.components[rs].sim_only = true;
    chip(&mut s, "TSOP38238", (70, 0), &[("VS", "5V"), ("GND", "GND"), ("OUT", "OUT"), ("IR", "IR")]);
    c(&mut s, "100n", (70, 25), "5V", "GND");
    save(&s, "ir_remote_tsop38238.schjson", crate::schematic::SheetSettings { tran_stop: "4m".into(), tran_step: "1u".into(), ..Default::default() });

    // the strain gauge
    let mut s = sch_core::Schematic::default();
    v(&mut s, "5", (-60, 0), "VCC", "GND");
    v(&mut s, "5", (-60, 20), "GND", "VEE");
    r(&mut s, "350", (-20, -10), "VCC", "SP");
    r(&mut s, "350", (-20, 10), "SP", "GND");
    r(&mut s, "350", (5, -10), "VCC", "SN");
    r(&mut s, "349.3", (5, 10), "SN", "GND");
    chip(&mut s, "INA128P", (45, 0), &[("IN+", "SP"), ("IN-", "SN"), ("RG1", "RGA"), ("RG2", "RGB"), ("OUT", "OUT"), ("REF", "GND"), ("V+", "VCC"), ("V-", "VEE")]);
    r(&mut s, "499", (45, -25), "RGA", "RGB");
    r(&mut s, "10k", (80, 0), "OUT", "GND");
    c(&mut s, "100n", (45, 30), "VCC", "GND");
    c(&mut s, "100n", (45, 40), "VEE", "GND");
    save(&s, "strain_gauge_ina128.schjson", Default::default());

    // the 20 W amplifier: the data sheet's circuit
    let mut s = sch_core::Schematic::default();
    v(&mut s, "25", (-60, -10), "VCC", "GND");
    v(&mut s, "25", (-60, 10), "GND", "VEE");
    v(&mut s, "SIN(0 0.8 1k)", (-60, 30), "IN", "GND");
    c(&mut s, "2.2u", (-25, 0), "IN", "INP");
    r(&mut s, "22k", (-25, 15), "INP", "GND");
    chip(&mut s, "LM1875T", (15, 0), &[("IN+", "INP"), ("IN-", "FB"), ("OUT", "OUT"), ("V+", "VCC"), ("V-", "VEE")]);
    // on a heat sink of 2 deg C/W (3 deg C/W inside)
    let amp = s.components.iter_mut().rfind(|c| c.refdes == "U1").unwrap();
    amp.heatsink = 2.0;
    r(&mut s, "20k", (15, -25), "OUT", "FB");
    r(&mut s, "1k", (15, 25), "FB", "FBC");
    let low = c(&mut s, "22u", (15, 35), "FBC", "GND");
    s.components[low].footprint = "CP_Radial_D5.0mm_P2.00mm".into();
    r(&mut s, "1", (50, -10), "OUT", "ZOB");
    let zobel = c(&mut s, "220n", (50, 5), "ZOB", "GND");
    s.components[zobel].footprint = "C_1206".into();
    let speaker = r(&mut s, "8", (75, 0), "OUT", "GND");
    s.components[speaker].footprint = "TerminalBlock_1x02_P5.08mm".into();
    for (k, rail) in ["VCC", "VEE"].into_iter().enumerate() {
        let small = c(&mut s, "100n", (50 + 25 * k as i32, 25), rail, "GND");
        s.components[small].footprint = "C_1206".into();
        let big = c(&mut s, "100u", (50 + 25 * k as i32, 35), rail, "GND");
        s.components[big].footprint = "CP_Radial_D10.0mm_P5.00mm".into();
    }
    save(&s, "audio_lm1875.schjson", crate::schematic::SheetSettings { tran_stop: "20m".into(), tran_step: "5u".into(), ..Default::default() });
}

/// The sketches of the samples whose parts speak on the chip's own pins (run by the live view's tests as well).
pub const THERMOMETER_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/thermometer.ino");

pub const DISTANCE_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/distance_light.ino");

pub const SCALE_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/scale.ino");

pub const SPI_LOGGER_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/spi_logger.ino");

/// The samples of the parts on the Nano's own pins (avr-sim's c/pin_parts.c): a DS18B20's temperature on four digits behind a MAX7219, an
/// HC-SR04's distance as the light of four WS2812B, a load cell read by an HX711, and an MCP3008, a 25LC256 and a DHT22 together.
/// `cargo test -p app write_pin_part_examples -- --ignored`
#[test]
#[ignore]
fn write_pin_part_examples() {
    let nano = [("5V", "5V"), ("4", "GND"), ("29", "GND")];

    // the thermometer
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D2", "DQ"), ("D10", "LOAD"), ("D11", "DIN"), ("D13", "CLK")]].concat());
    chip(&mut s, "DS18B20", (0, 45), &[("DQ", "DQ"), ("VDD", "5V"), ("GND", "GND")]);
    let segs = ["A", "B", "C", "D", "E", "F", "G", "DP"].map(|x| (format!("SEG{x}"), format!("S{x}")));
    let mut pins = vec![("DIN", "DIN"), ("CLK", "CLK"), ("LOAD", "LOAD"), ("ISET", "ISET"), ("V+", "5V"), ("GND", "GND"), ("DIG0", "K1"), ("DIG1", "K2"), ("DIG2", "K3"), ("DIG3", "K4")];
    pins.extend(segs.iter().map(|(a, b)| (a.as_str(), b.as_str())));
    chip(&mut s, "MAX7219CNG", (65, 0), &pins);
    // the right-hand digit is the first
    let mut pins = vec![("DIG4", "K1"), ("DIG3", "K2"), ("DIG2", "K3"), ("DIG1", "K4")];
    pins.extend(["a", "b", "c", "d", "e", "f", "g", "dp"].into_iter().zip(segs.iter().map(|(_, b)| b.as_str())));
    chip(&mut s, "CC56-12SRWA", (120, 0), &pins);
    r(&mut s, "30k", (65, 50), "5V", "ISET");
    r(&mut s, "4.7k", (0, 65), "5V", "DQ");
    c(&mut s, "100n", (65, 60), "5V", "GND");
    let big = c(&mut s, "10u", (65, 70), "5V", "GND");
    s.components[big].footprint = "CP_Radial_D5_P2.0".into();
    save(&s, "thermometer_max7219.schjson", real(&u, THERMOMETER_SKETCH));

    // the distance light
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D3", "TRIG"), ("D4", "ECHO"), ("D6", "DATA")]].concat());
    chip(&mut s, "HC-SR04", (60, -15), &[("VCC", "5V"), ("GND", "GND"), ("TRIG", "TRIG"), ("ECHO", "ECHO"), ("DIST", "DIST")]);
    let far = v(&mut s, "0.8", (95, -15), "DIST", "GND");
    s.components[far].sim_only = true;
    r(&mut s, "330", (45, 15), "DATA", "L0");
    for k in 0..4 {
        let (din, dout) = (format!("L{k}"), format!("L{}", k + 1));
        let mut pins = vec![("VDD", "5V"), ("VSS", "GND"), ("DIN", din.as_str())];
        if k < 3 {
            pins.push(("DOUT", &dout));
        }
        chip(&mut s, "WS2812B", (30 + 30 * k, 40), &pins);
        c(&mut s, "100n", (30 + 30 * k, 60), "5V", "GND");
    }
    save(&s, "distance_ws2812b.schjson", real(&u, DISTANCE_SKETCH));

    // the scale: a load cell's bridge of 350 ohm; V1 is the load (1 V a kilogram), as the bridge's own small voltage
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D2", "SCK"), ("D3", "DOUT")]].concat());
    chip(
        &mut s,
        "HX711",
        (60, 0),
        &[("PD_SCK", "SCK"), ("DOUT", "DOUT"), ("INA+", "SP"), ("INA-", "SN"), ("INB+", "GND"), ("INB-", "GND"), ("VSUP", "5V"), ("AVDD", "5V"), ("DVDD", "5V"), ("AGND", "GND"), ("VFB", "GND"), ("VBG", "VBG"), ("RATE", "GND"), ("XI", "GND")],
    );
    c(&mut s, "100n", (60, 40), "VBG", "GND");
    c(&mut s, "100n", (60, 50), "5V", "GND");
    let big = c(&mut s, "10u", (60, 60), "5V", "GND");
    s.components[big].footprint = "CP_Radial_D5_P2.0".into();
    r(&mut s, "350", (110, -20), "5V", "SP");
    r(&mut s, "350", (110, -5), "SP", "GND");
    r(&mut s, "350", (110, 10), "5V", "SN");
    r(&mut s, "350", (110, 25), "SN", "GND");
    let load = v(&mut s, "0.3", (150, 0), "LOAD", "GND");
    let push = r(&mut s, "175k", (150, 25), "LOAD", "SP");
    s.components[load].sim_only = true;
    s.components[push].sim_only = true;
    save(&s, "scale_hx711.schjson", real(&u, SCALE_SKETCH));

    // three on their wires
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[&nano[..], &[("D2", "DATA"), ("D9", "CSM"), ("D10", "CSA"), ("D11", "MOSI"), ("D12", "MISO"), ("D13", "SCK")]].concat());
    let mut pins = vec![("VDD", "5V"), ("VREF", "5V"), ("AGND", "GND"), ("DGND", "GND"), ("CS/SHDN", "CSA"), ("CLK", "SCK"), ("DIN", "MOSI"), ("DOUT", "MISO"), ("CH0", "KNOB")];
    pins.extend(["CH1", "CH2", "CH3", "CH4", "CH5", "CH6", "CH7"].map(|n| (n, "GND")));
    chip(&mut s, "MCP3008-I/P", (60, 0), &pins);
    chip(&mut s, "25LC256-I/P", (60, 45), &[("VCC", "5V"), ("VSS", "GND"), ("CS", "CSM"), ("SCK", "SCK"), ("SI", "MOSI"), ("SO", "MISO"), ("WP", "5V"), ("HOLD", "5V")]);
    chip(&mut s, "DHT22 (AM2303)", (0, 45), &[("VDD", "5V"), ("GND", "GND"), ("DATA", "DATA")]);
    r(&mut s, "10k", (0, 65), "5V", "DATA");
    let vr = s.add(Kind::Pot, (105, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    c(&mut s, "100n", (105, 40), "5V", "GND");
    c(&mut s, "1u", (105, 50), "5V", "GND");
    save(&s, "spi_logger_mcp3008.schjson", real(&u, SPI_LOGGER_SKETCH));
}

/// The sketch of the DAC and ADC sample (avr-sim's tests/firmware/dac_adc.ino).
pub const DAC_ADC_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/dac_adc.ino");

/// Samples of the classic ICs added on 2026-12-31: a counter that drives a digit by itself (CD4026B), a bar of LEDs that measures a battery
/// (LM3914), a fast pulse through two couplers (PC817 and 6N137), and a DAC read back by an ADC (MCP4921 and MCP3208 on a Nano).
/// `cargo test -p app write_counter_and_meter_examples -- --ignored`
#[test]
#[ignore]
fn write_counter_and_meter_examples() {

    // the counter: about 10 Hz, a digit without a decoder
    let mut s = sch_core::Schematic::default();
    v(&mut s, "9", (-50, 0), "9V", "GND");
    chip(&mut s, "LMC555", (-10, 0), &[("8", "9V"), ("4", "9V"), ("1", "GND"), ("5", "CONT"), ("7", "DIS"), ("6", "CAP"), ("2", "CAP"), ("3", "CLK")]);
    r(&mut s, "10k", (-15, 30), "9V", "DIS");
    r(&mut s, "68k", (15, 30), "DIS", "CAP");
    c(&mut s, "1u", (-15, 45), "CAP", "GND");
    c(&mut s, "10n", (15, 45), "CONT", "GND");
    let segs = ["a", "b", "c", "d", "e", "f", "g"];
    let (from, to) = (segs.map(|x| format!("Q{x}")), segs.map(|x| format!("S{x}")));
    let mut pins = vec![("CLOCK", "CLK"), ("INH", "GND"), ("RESET", "RST"), ("DEI", "9V"), ("CO", "CARRY"), ("VDD", "9V"), ("VSS", "GND")];
    pins.extend(segs.iter().zip(&from).map(|(a, b)| (*a, b.as_str())));
    chip(&mut s, "CD4026B", (45, 0), &pins);
    c(&mut s, "100n", (45, 40), "9V", "RST");
    r(&mut s, "100k", (45, 55), "RST", "GND");
    for (k, (a, b)) in from.iter().zip(&to).enumerate() {
        r(&mut s, "1k", (85, -25 + 9 * k as i32), a, b);
    }
    let mut pins = vec![("COM", "GND")];
    pins.extend(segs.iter().zip(&to).map(|(a, b)| (*a, b.as_str())));
    chip(&mut s, "SEG7_CC_0.56", (120, 0), &pins);
    save(&s, "counter_4026.schjson", tran("1.6", "0.5m"));

    // the battery's meter: 10 to 15 V as 0.64 to 0.96 V, the bar's ten steps between half and all of the reference's 1.28 V
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PWL(0 9 1 15)", (-55, 0), "BAT", "GND");
    v(&mut s, "5", (-55, 30), "5V", "GND");
    r(&mut s, "100k", (-25, -10), "BAT", "SIG");
    r(&mut s, "9.31k", (-25, 5), "SIG", "GND");
    r(&mut s, "1.2k", (-25, 25), "REF", "GND");
    chip(&mut s, "LM3914N-1", (15, 0), &[("SIG", "SIG"), ("RHI", "REF"), ("RLO", "GND"), ("REFOUT", "REF"), ("REFADJ", "GND"), ("MODE", "5V"), ("V+", "5V"), ("V-", "GND")]
        .into_iter()
        .chain([("LED1", "L1"), ("LED2", "L2"), ("LED3", "L3"), ("LED4", "L4"), ("LED5", "L5"), ("LED6", "L6"), ("LED7", "L7"), ("LED8", "L8"), ("LED9", "L9"), ("LED10", "L10")])
        .collect::<Vec<_>>());
    c(&mut s, "2.2u", (-25, 40), "5V", "GND");
    for k in 0..10 {
        two(&mut s, Kind::Led, "", (55, -45 + 10 * k), ("A", "5V"), ("K", &format!("L{}", 10 - k)));
    }
    save(&s, "battery_bar_lm3914.schjson", tran("1", "1m"));

    // two couplers and one pulse train of 500 kHz
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PULSE(0 5 1u 5n 5n 1u 2u)", (-55, 0), "IN", "GND");
    v(&mut s, "5", (90, 0), "5V", "GND2");
    r(&mut s, "330", (-25, -15), "IN", "A1");
    chip(&mut s, "PC817", (10, -15), &[("A", "A1"), ("K", "GND"), ("C", "SLOW"), ("E", "GND2")]);
    r(&mut s, "1k", (45, -15), "5V", "SLOW");
    r(&mut s, "330", (-25, 20), "IN", "A2");
    chip(&mut s, "6N137M", (10, 20), &[("A", "A2"), ("K", "GND"), ("VO", "FAST"), ("VCC", "5V"), ("GND", "GND2")]);
    r(&mut s, "1k", (45, 10), "5V", "FAST");
    c(&mut s, "100n", (45, 25), "5V", "GND2");
    r(&mut s, "10Meg", (-25, 40), "GND2", "GND");
    save(&s, "fast_coupler_6n137.schjson", tran("10u", "10n"));

    // the DAC and the ADC on the same three wires
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("D9", "CSD"), ("D10", "CSA"), ("D11", "MOSI"), ("D12", "MISO"), ("D13", "SCK")]);
    chip(&mut s, "MCP4921-E/P", (60, -20), &[("VDD", "5V"), ("AVSS", "GND"), ("CS", "CSD"), ("SCK", "SCK"), ("SDI", "MOSI"), ("LDAC", "GND"), ("VREFA", "5V"), ("VOUTA", "DAC")]);
    let mut pins = vec![("VDD", "5V"), ("VREF", "5V"), ("AGND", "GND"), ("DGND", "GND"), ("CS/SHDN", "CSA"), ("CLK", "SCK"), ("DIN", "MOSI"), ("DOUT", "MISO"), ("CH0", "OUT")];
    pins.extend(["CH1", "CH2", "CH3", "CH4", "CH5", "CH6", "CH7"].map(|n| (n, "GND")));
    chip(&mut s, "MCP3208-CI/P", (60, 25), &pins);
    r(&mut s, "1k", (100, -20), "DAC", "OUT");
    c(&mut s, "100n", (100, -5), "OUT", "GND");
    c(&mut s, "100n", (100, 15), "5V", "GND");
    c(&mut s, "1u", (100, 30), "5V", "GND");
    save(&s, "dac_adc_mcp4921.schjson", real(&u, DAC_ADC_SKETCH));
}

/// The sketch of the thermometer with a bar of LEDs (avr-sim's tests/firmware/thermo_bar.ino).
pub const THERMO_BAR_SKETCH: &str = include_str!("../../../../avr-sim/tests/firmware/thermo_bar.ino");

/// Samples of the third batch of 2026-12-31: the 723 as a 5 V supply that limits its current, a boost converter with the current-mode
/// controller UC3843, and a thermometer (MCP9808) with a bar of eight LEDs (MCP23008) on a Nano's I2C.
/// `cargo test -p app write_supply_and_thermometer_examples -- --ignored`
#[test]
#[ignore]
fn write_supply_and_thermometer_examples() {
    // the 723: 5 V from a part of its 7.15 V; 10 ohm for 65 mA; after 5 ms a second load asks for twice as much
    let mut s = sch_core::Schematic::default();
    v(&mut s, "12", (-60, 0), "VIN", "GND");
    c(&mut s, "10u", (-60, 20), "VIN", "GND");
    chip(&mut s, "LM723CN", (0, 0), &[("V+", "VIN"), ("VC", "VIN"), ("V-", "GND"), ("VREF", "REF"), ("IN+", "SET"), ("IN-", "FB"), ("COMP", "COMP"), ("VOUT", "DRV"), ("CL", "DRV"), ("CS", "OUT")]);
    r(&mut s, "2.15k", (-30, 30), "REF", "SET");
    r(&mut s, "4.99k", (-30, 42), "SET", "GND");
    c(&mut s, "4.7u", (-30, 54), "REF", "GND");
    c(&mut s, "100p", (5, 30), "COMP", "FB");
    r(&mut s, "1.5k", (5, 42), "OUT", "FB");
    r(&mut s, "10", (45, 0), "DRV", "OUT");
    c(&mut s, "1u", (45, 15), "OUT", "GND");
    for (value, at, to) in [("220", (45, 30), "GND"), ("47", (80, 0), "SW")] {
        let load = r(&mut s, value, at, "OUT", to);
        s.components[load].footprint = "R_1206".into();
    }
    chip(&mut s, "2N7000", (80, 20), &[("D", "SW"), ("G", "GATE"), ("S", "GND")]);
    let g = v(&mut s, "PULSE(0 10 5m 10u 10u 5m 20m)", (80, 45), "GATE", "GND");
    s.components[g].sim_only = true;
    save(&s, "lm723_supply.schjson", tran("15m", "10u"));

    // the boost converter: 12 V to 18 V, 0.5 A, 100 kHz
    let mut s = sch_core::Schematic::default();
    v(&mut s, "12", (-70, 0), "VIN", "GND");
    c(&mut s, "100u", (-70, 20), "VIN", "GND");
    chip(&mut s, "UC3843N", (-15, 0), &[("VCC", "VIN"), ("GND", "GND"), ("VREF", "REF"), ("RT/CT", "RTCT"), ("VFB", "FB"), ("COMP", "COMP"), ("ISENSE", "CS"), ("OUT", "DRV")]);
    r(&mut s, "10k", (-40, 35), "REF", "RTCT");
    c(&mut s, "1.8n", (-40, 47), "RTCT", "GND");
    c(&mut s, "100n", (-40, 59), "REF", "GND");
    r(&mut s, "47k", (0, 35), "COMP", "CZ");
    c(&mut s, "10n", (0, 47), "CZ", "FB");
    c(&mut s, "100n", (0, 59), "VIN", "GND");
    two(&mut s, Kind::Inductor, "47u", (45, -25), ("1", "VIN"), ("2", "SW"));
    r(&mut s, "10", (30, 5), "DRV", "GATE");
    chip(&mut s, "IRF540N", (60, 5), &[("D", "SW"), ("G", "GATE"), ("S", "SRC")]);
    let sense = r(&mut s, "0.33", (60, 25), "SRC", "GND");
    s.components[sense].footprint = "R_2512".into();
    r(&mut s, "1k", (40, 40), "SRC", "CS");
    c(&mut s, "470p", (40, 52), "CS", "GND");
    two(&mut s, Kind::Diode, "1N5822", (80, -25), ("A", "SW"), ("K", "OUT"));
    c(&mut s, "47u ESR=0.05", (100, -5), "OUT", "GND");
    r(&mut s, "62k", (100, 10), "OUT", "FB");
    r(&mut s, "10k", (100, 22), "FB", "GND");
    let load = two(&mut s, Kind::ISource, "0.5", (100, 40), ("+", "GND"), ("-", "OUT"));
    s.components[load].sim_only = true;
    save(&s, "uc3843_boost.schjson", tran("4m", "0.1u"));

    // the thermometer
    let mut s = sch_core::Schematic::default();
    let u = chip(&mut s, "ARDUINO_NANO", (0, 0), &[("5V", "5V"), ("4", "GND"), ("29", "GND"), ("A4", "SDA"), ("A5", "SCL")]);
    chip(&mut s, "MCP9808T-E/MS", (60, -25), &[("VDD", "5V"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("A0", "GND"), ("A1", "GND"), ("A2", "GND")]);
    let lamps = ["L0", "L1", "L2", "L3", "L4", "L5", "L6", "L7"];
    let gp = ["GP0", "GP1", "GP2", "GP3", "GP4", "GP5", "GP6", "GP7"];
    let mut pins = vec![("VDD", "5V"), ("VSS", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("RESET", "5V"), ("A0", "GND"), ("A1", "GND"), ("A2", "GND")];
    pins.extend(gp.iter().zip(&lamps).map(|(a, b)| (*a, *b)));
    chip(&mut s, "MCP23008-E/P", (60, 20), &pins);
    for (k, l) in lamps.iter().enumerate() {
        let mid = format!("K{k}");
        two(&mut s, Kind::Led, "", (100, -40 + 12 * k as i32), ("A", l), ("K", &mid));
        r(&mut s, "1k", (130, -40 + 12 * k as i32), &mid, "GND");
    }
    r(&mut s, "4.7k", (0, 40), "5V", "SDA");
    r(&mut s, "4.7k", (0, 50), "5V", "SCL");
    c(&mut s, "100n", (60, 55), "5V", "GND");
    c(&mut s, "100n", (60, 65), "5V", "GND");
    save(&s, "thermo_bar_mcp9808.schjson", real(&u, THERMO_BAR_SKETCH));
}

/// Samples of the thyristors: a crowbar (BT151, a zener and a fuse) and an alarm that stays on (BT169D).
/// `cargo test -p app write_thyristor_examples -- --ignored`
#[test]
#[ignore]
fn write_thyristor_examples() {
    // a crowbar: the 5 V rail's regulator fails at 20 ms and lets 12 V through; the zener's current fires the thyristor, which shorts the
    // rail until the fuse has blown
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PWL(0 0 1m 5 20m 5 20.1m 12)", (-70, 0), "SRC", "GND");
    let src = r(&mut s, "0.3", (-70, 18), "SRC", "IN");
    s.components[src].sim_only = true;
    chip(&mut s, "5SF2-R", (-35, 0), &[("1", "IN"), ("2", "OUT")]);
    chip(&mut s, "1N4734A", (-5, -8), &[("K", "OUT"), ("A", "GATE")]);
    r(&mut s, "100", (-5, 12), "GATE", "GND");
    chip(&mut s, "BT151-500R", (25, 0), &[("A", "OUT"), ("G", "GATE"), ("K", "GND")]);
    let load = r(&mut s, "10", (55, 0), "OUT", "GND");
    s.components[load].sim_only = true;
    save(&s, "crowbar_bt151.schjson", tran("60m", "20u"));

    // an alarm that stays on: a 1 ms pulse of the sensor fires the BT169D, the lamp (an LED) stays lit until the supply is cut
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PWL(0 5 60m 5 61m 0 70m 0 71m 5)", (-60, 0), "VCC", "GND");
    let sensor = v(&mut s, "PULSE(0 3.3 10m 10u 10u 1m 1)", (-60, 25), "SENSOR", "GND");
    s.components[sensor].sim_only = true;
    r(&mut s, "2.2k", (-25, 25), "SENSOR", "GATE");
    r(&mut s, "1k", (-25, 40), "GATE", "GND");
    r(&mut s, "220", (0, -10), "VCC", "LAMP");
    two(&mut s, Kind::Led, "", (20, -10), ("A", "LAMP"), ("K", "LATCH"));
    chip(&mut s, "BT169D", (20, 20), &[("A", "LATCH"), ("G", "GATE"), ("K", "GND")]);
    save(&s, "alarm_latch_bt169.schjson", tran("100m", "50u"));
}

/// Samples of the leaded and chip series of 2026-12-31: a fast chip fuse beside a time-lag glass tube in front of the same large capacitor
/// (the inrush opens the fast one, the overload at 0.2 s the slow one), and a 24 V motor switched on the high side by an IRF4905.
/// `cargo test -p app write_fuse_and_high_side_examples -- --ignored`
#[test]
#[ignore]
fn write_fuse_and_high_side_examples() {
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PWL(0 0 1m 0 1.01m 12)", (-60, 0), "IN", "GND");
    let src = r(&mut s, "0.05", (-60, 15), "IN", "VIN");
    s.components[src].sim_only = true;
    for (k, fuse) in ["SF-1206F200-2", "5ST2-R"].iter().enumerate() {
        let y = 50 * k as i32;
        let (out, sw, gate) = (format!("OUT{}", k + 1), format!("SW{}", k + 1), "OVER");
        chip(&mut s, fuse, (0, y), &[("1", "VIN"), ("2", &out)]);
        c(&mut s, "1000u ESR=0.05", (40, y - 10), &out, "GND");
        let load = r(&mut s, "12", (40, y + 2), &out, "GND");
        s.components[load].sim_only = true;
        // the overload: 1.2 ohm from 0.2 s
        let over = r(&mut s, "1.2", (80, y - 10), &out, &sw);
        s.components[over].sim_only = true;
        chip(&mut s, "IRLZ34N", (80, y + 12), &[("D", &sw), ("G", gate), ("S", "GND")]);
    }
    let g = v(&mut s, "PULSE(0 5 0.2 1u 1u 10 20)", (-60, 40), "OVER", "GND");
    s.components[g].sim_only = true;
    save(&s, "fuse_fast_slow.schjson", tran("1", "0.5m"));

    let mut s = sch_core::Schematic::default();
    v(&mut s, "24", (-70, 0), "VIN", "GND");
    c(&mut s, "470u ESR=0.05", (-70, 20), "VIN", "GND");
    chip(&mut s, "IRF4905", (20, 0), &[("S", "VIN"), ("G", "GATE"), ("D", "OUT")]);
    chip(&mut s, "BZX55C12", (-20, -20), &[("K", "VIN"), ("A", "GATE")]);
    r(&mut s, "2.2k", (-20, 0), "VIN", "GATE");
    r(&mut s, "1k", (-20, 15), "GATE", "PULL");
    chip(&mut s, "2N7000", (-20, 40), &[("D", "PULL"), ("G", "PWM"), ("S", "GND")]);
    v(&mut s, "PULSE(0 5 0.1m 50n 50n 0.5m 1m)", (-70, 45), "PWM", "GND");
    chip(&mut s, "UF5402", (60, 30), &[("K", "OUT"), ("A", "GND")]);
    // the motor: its winding
    let l = two(&mut s, Kind::Inductor, "5m", (60, -10), ("1", "OUT"), ("2", "M"));
    let w = r(&mut s, "6", (60, 5), "M", "GND");
    s.components[l].sim_only = true;
    s.components[w].sim_only = true;
    save(&s, "highside_irf4905.schjson", tran("8m", "2u"));
}

/// Samples of the bench ICs of 2027-01-02: a tone decoder (LM567) that hears its own 10 kHz and not 13 kHz, and -5 V from 9 V by a
/// charge pump with a regulator (LT1054).
/// `cargo test -p app write_tone_and_charge_pump_examples -- --ignored`
#[test]
#[ignore]
fn write_tone_and_charge_pump_examples() {
    let mut s = sch_core::Schematic::default();
    v(&mut s, "5", (-70, 0), "VCC", "GND");
    // the two tones on 1 V, chosen by a 1-to-2 analog switch: 10 kHz up to 20 ms, then 13 kHz, and 10 kHz again from 40 ms
    for (y, value, tone) in [(20, "SIN(1 0.28 10k)", "T10"), (40, "SIN(1 0.28 13k)", "T13"), (60, "PULSE(0 5 20m 1u 1u 20m 1)", "SEL")] {
        let i = v(&mut s, value, (-70, y), tone, "GND");
        s.components[i].sim_only = true;
    }
    chip(&mut s, "SN74LVC1G3157DBVR", (-35, 25), &[("VCC", "VCC"), ("GND", "GND"), ("B1", "T10"), ("B2", "T13"), ("S", "SEL"), ("A", "TONE")]);
    c(&mut s, "100n", (-35, 45), "TONE", "IN");
    chip(&mut s, "LM567CN", (10, 25), &[("V+", "VCC"), ("GND", "GND"), ("IN", "IN"), ("RT", "RT"), ("CT", "CT"), ("LF", "LF"), ("OF", "OF"), ("OUT", "OUT")]);
    // the centre: 1 / (1.1 x 9.1 k x 10 n) = 10 kHz
    r(&mut s, "9.1k", (-35, 60), "RT", "CT");
    c(&mut s, "10n", (-35, 72), "CT", "GND");
    c(&mut s, "47n", (10, 50), "LF", "GND");
    c(&mut s, "150n", (10, 62), "OF", "GND");
    c(&mut s, "100n", (10, 74), "VCC", "GND");
    // the output sinks: an LED from the supply
    r(&mut s, "10k", (45, 50), "VCC", "OUT");
    r(&mut s, "1k", (45, 10), "VCC", "LAMP");
    two(&mut s, Kind::Led, "", (45, 25), ("A", "LAMP"), ("K", "OUT"));
    save(&s, "tone_lm567.schjson", tran("50m", "2u"));

    // -5 V from 9 V: 2.5 V and the divider hold FB at 1.2 V
    let mut s = sch_core::Schematic::default();
    v(&mut s, "PWL(0 0 0.1m 9)", (-60, 0), "VIN", "GND");
    c(&mut s, "10u ESR=0.05", (-60, 20), "VIN", "GND");
    chip(&mut s, "LT1054CP", (0, 0), &[("VCC", "VIN"), ("GND", "GND"), ("CAP+", "CP"), ("CAP-", "CN"), ("VREF", "REF"), ("FB/SHDN", "FB"), ("VOUT", "N5V")]);
    c(&mut s, "100u ESR=0.1", (-35, 30), "CP", "CN");
    r(&mut s, "20k", (40, -15), "REF", "FB");
    r(&mut s, "100k", (40, -3), "FB", "N5V");
    c(&mut s, "2n", (40, 9), "FB", "N5V");
    c(&mut s, "100u ESR=0.1", (40, 21), "GND", "N5V");
    let load = r(&mut s, "100", (40, 33), "GND", "N5V");
    s.components[load].sim_only = true;
    save(&s, "minus5v_lt1054.schjson", tran("20m", "2u"));
}

/// Samples of the series of 2027-01-02: the same 3.3 V buck output with an electrolytic, a conductive polymer and a leaded ceramic
/// capacitor, and the same surge into a 600 W and a 1500 W TVS.
/// `cargo test -p app write_polymer_and_surge_examples -- --ignored`
#[test]
#[ignore]
fn write_polymer_and_surge_examples() {
    let mut s = sch_core::Schematic::default();
    // the switch and the diode of a 12 V buck at 200 kHz: 27.5 % of 12 V is 3.3 V
    let sw = v(&mut s, "PULSE(0 12 0 20n 20n 1.355u 5u)", (-60, 0), "SW", "GND");
    s.components[sw].sim_only = true;
    for (k, (cap, a, b)) in [("UHE1C331MPD", "1", "2"), ("A759KS337M1CAAE015", "1", "2"), ("RDEC71E226K3K1H03B", "1", "2")].iter().enumerate() {
        let y = 32 * k as i32;
        let out = format!("OUT{}", k + 1);
        two(&mut s, Kind::Inductor, "10u", (-20, y), ("1", "SW"), ("2", &out));
        chip(&mut s, cap, (20, y), &[(a, &out), (b, "GND")]);
        let load = r(&mut s, "1.65", (55, y), &out, "GND");
        s.components[load].sim_only = true;
    }
    save(&s, "buck_ripple_capacitors.schjson", tran("6m", "0.2u"));

    // the surge: 10/1000 us, 90 V behind 2 ohm on top of 24 V
    let mut s = sch_core::Schematic::default();
    let src = v(&mut s, "EXP(24 95 1m 3u 1.01m 1.44m)", (-60, 0), "SURGE", "GND");
    s.components[src].sim_only = true;
    for (k, tvs) in ["SMBJ26A", "SMCJ26A"].iter().enumerate() {
        let y = 40 * k as i32;
        let rail = format!("VIN{}", k + 1);
        let line = r(&mut s, "2", (-20, y), "SURGE", &rail);
        s.components[line].sim_only = true;
        chip(&mut s, tvs, (20, y), &[("K", &rail), ("A", "GND")]);
        let load = r(&mut s, "240", (55, y), &rail, "GND");
        s.components[load].sim_only = true;
    }
    save(&s, "surge_tvs_600w_1500w.schjson", tran("5m", "2u"));
}
