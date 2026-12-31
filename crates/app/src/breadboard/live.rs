//! "動かしながら見る" on the breadboard (candidate B6 ②): with the power on, the transient run of `sim-core` is kept open
//! (`sim_core::TranRun`) and solved on to the time of the display each frame, as the live logic view of the schematic does. The
//! LEDs glow by their current now, the switches and push buttons are clicked (their model's position source changed between
//! frames, `TranRun::set_source`), the meter reads the voltage now and the scope draws the last seconds of its net. A circuit
//! faster than the screen is slowed down by the speed setting; a frame that takes too long to solve leaves the run behind the
//! clock rather than freezing the window.

use super::pin_parts::{self, PinSensor};
use avr_sim::Chip;
use sim_core::{TranRun, TranSettings, Waveform};
use std::collections::{BTreeMap, VecDeque};

/// The first end of the run (simulated seconds); it is pushed on when reached.
const SIM_STOP: f64 = 10.0;
/// The speeds offered (simulated seconds per second of the screen) and their names.
pub const SPEEDS: [(f64, &str); 4] = [(1.0, "実時間"), (0.1, "1/10"), (0.01, "1/100"), (0.001, "1/1000")];
/// Seconds of the screen the scope keeps.
const SCOPE_SPAN: f64 = 3.0;
/// The most time one frame may spend solving (seconds of the wall clock); past it the run falls behind.
const FRAME_BUDGET: f64 = 0.04;

/// A switch on the breadboard: its part, the source in its model that holds the position, push button or slide switch, and where it is.
#[derive(Clone, Debug)]
pub struct Switch {
    pub refdes: String,
    source: String,
    pub push: bool,
    pub on: bool,
}

/// What is turned while the circuit runs: a supply or a source off the board (a bench supply's knob, the light on a light sensor's
/// input; volts), or a potentiometer on the board (how far its knob is turned, 0..1). Its part, the value it was drawn with, and
/// the value now.
#[derive(Clone, Debug)]
pub struct Knob {
    pub refdes: String,
    pub nominal: f64,
    pub value: f64,
    /// A potentiometer: its whole resistance (ohms); its two halves `<refdes>.A` and `.B` are set from the position.
    pub pot: Option<f64>,
}

impl Knob {
    /// The range of the slider: a potentiometer's whole turn, or from 0 to twice the drawn voltage (at least 1 V either way).
    pub fn range(&self) -> std::ops::RangeInclusive<f64> {
        if self.pot.is_some() {
            return 0.0..=1.0;
        }
        let far = (2.0 * self.nominal.abs()).max(1.0);
        if self.nominal < 0.0 { -far..=0.0 } else { 0.0..=far }
    }
}

pub struct Live {
    run: Option<TranRun>,
    /// The circuit it runs.
    circuit: sim_core::Circuit,
    pub error: Option<String>,
    /// Simulated seconds per second of the screen.
    pub speed: f64,
    last_frame: Option<f64>,
    /// The run is behind the clock (the last frame ran out of its budget).
    pub behind: bool,
    volts: BTreeMap<String, f64>,
    /// The current of each kept element now (by element name, `D1`).
    currents: BTreeMap<String, f64>,
    pub switches: Vec<Switch>,
    pub knobs: Vec<Knob>,
    /// The push button held down by the mouse.
    held: Option<usize>,
    /// The scope: its net and the points of the last `SCOPE_SPAN` seconds of the screen (simulated time, volts).
    probe: Option<String>,
    trace: VecDeque<(f64, f64)>,
    /// The microcontroller boards running their sketches (B6 ⑤).
    pub mcus: Vec<Mcu>,
    /// The sensors a real chip reads over I2C (W5 ⑤): what they measure is the room's temperature and `humidity`.
    pub sensors: Vec<I2cSensor>,
    /// The parts it speaks to on its other pins (`pin_parts`).
    pub parts: Vec<PinSensor>,
    pub room_c: f64,
    pub humidity: f64,
    /// Supplies given before their board is added (`set_supply`).
    pending_supply: BTreeMap<String, [Option<String>; 2]>,
    /// The servos on the board (`add_servo`) and the circuit's time they were last moved at.
    pub servos: Vec<Servo>,
    servo_time: f64,
}

/// What a part on the I2C bus is to a real chip that reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum I2cKind {
    /// An SHT31 module (`SHT31_MODULE`).
    Sht31,
    /// A 24-series EEPROM: its bytes, its page, whether it answers at all of 0x50..0x57, the lowest supply it runs on.
    Eeprom { size: u32, page: u32, any: bool, vmin: f64 },
    /// A part that is registers on the bus: a DAC, an ADC, a port expander, a clock.
    Chip(avr_sim::Chip),
}

impl I2cKind {
    /// The kind of a part by its model's name.
    pub fn of(model: &str) -> Option<I2cKind> {
        Some(match model {
            "SHT31_MODULE" => I2cKind::Sht31,
            "EEPROM_24LC256" => I2cKind::Eeprom { size: 32768, page: 64, any: false, vmin: 2.5 },
            "EEPROM_CAT24C256" => I2cKind::Eeprom { size: 32768, page: 64, any: false, vmin: 1.8 },
            "EEPROM_24LC02B" => I2cKind::Eeprom { size: 256, page: 8, any: true, vmin: 2.5 },
            "I2C_MCP4725" => I2cKind::Chip(Chip::Mcp4725),
            "I2C_ADS1115" => I2cKind::Chip(Chip::Ads1115),
            "I2C_MCP23017" => I2cKind::Chip(Chip::Mcp23017),
            "I2C_DS1307" => I2cKind::Chip(Chip::Ds1307),
            "I2C_DS3231" => I2cKind::Chip(Chip::Ds3231),
            "I2C_INA219" => I2cKind::Chip(Chip::Ina219),
            "I2C_INA226" => I2cKind::Chip(Chip::Ina226),
            "I2C_LM75B" => I2cKind::Chip(Chip::Lm75),
            "I2C_BH1750" => I2cKind::Chip(Chip::Bh1750),
            "I2C_BME280" => I2cKind::Chip(Chip::Bme280),
            "I2C_PCA9685" => I2cKind::Chip(Chip::Pca9685),
            "I2C_TMP102" => I2cKind::Chip(Chip::Tmp102),
            "I2C_MCP3421" => I2cKind::Chip(Chip::Mcp3421),
            "I2C_ADS1015" => I2cKind::Chip(Chip::Ads1015),
            "I2C_TMP117" => I2cKind::Chip(Chip::Tmp117),
            "I2C_MCP9808" => I2cKind::Chip(Chip::Mcp9808),
            "I2C_MCP23008" => I2cKind::Chip(Chip::Mcp23008),
            "I2C_BMP280" => I2cKind::Chip(Chip::Bmp280),
            "I2C_VEML7700" => I2cKind::Chip(Chip::Veml7700),
            _ => return None,
        })
    }

    /// The names of its pins, in the order of `I2cSensor::nets`: supply, ground, SCL, SDA, then the address pins and WP, or a register part's
    /// other inputs.
    pub fn pins(self) -> &'static [&'static str] {
        match self {
            I2cKind::Sht31 => &["VIN", "GND", "SCL", "SDA", "ADR"],
            I2cKind::Eeprom { .. } => &["VCC", "VSS", "SCL", "SDA", "A0", "A1", "A2", "WP"],
            I2cKind::Chip(Chip::Mcp4725) => &["VDD", "VSS", "SCL", "SDA", "A0"],
            I2cKind::Chip(Chip::Ads1115 | Chip::Ads1015) => &["VDD", "GND", "SCL", "SDA", "ADDR", "AIN0", "AIN1", "AIN2", "AIN3"],
            I2cKind::Chip(Chip::Mcp23017) => &[
                "VDD", "VSS", "SCL", "SDA", "A0", "A1", "A2", "RESET", "GPA0", "GPA1", "GPA2", "GPA3", "GPA4", "GPA5", "GPA6", "GPA7", "GPB0", "GPB1",
                "GPB2", "GPB3", "GPB4", "GPB5", "GPB6", "GPB7",
            ],
            I2cKind::Chip(Chip::Mcp23008) => &["VDD", "VSS", "SCL", "SDA", "A0", "A1", "A2", "RESET", "GP0", "GP1", "GP2", "GP3", "GP4", "GP5", "GP6", "GP7"],
            I2cKind::Chip(Chip::Mcp9808) => &["VDD", "GND", "SCL", "SDA", "A0", "A1", "A2"],
            I2cKind::Chip(Chip::Veml7700) => &["VDD", "GND", "SCL", "SDA", "LUX"],
            I2cKind::Chip(Chip::Ds1307 | Chip::Ds3231) => &["VCC", "GND", "SCL", "SDA"],
            I2cKind::Chip(Chip::Ina219) => &["VS", "GND", "SCL", "SDA", "A0", "A1", "IN+", "IN-"],
            I2cKind::Chip(Chip::Ina226) => &["VS", "GND", "SCL", "SDA", "A0", "A1", "IN+", "IN-", "VBUS"],
            I2cKind::Chip(Chip::Lm75) => &["VS", "GND", "SCL", "SDA", "A0", "A1", "A2"],
            I2cKind::Chip(Chip::Tmp102 | Chip::Tmp117) => &["V+", "GND", "SCL", "SDA", "ADD0"],
            I2cKind::Chip(Chip::Mcp3421) => &["VDD", "VSS", "SCL", "SDA", "VIN+", "VIN-"],
            I2cKind::Chip(Chip::Bh1750) => &["VCC", "GND", "SCL", "SDA", "ADDR", "DVI", "LUX"],
            I2cKind::Chip(Chip::Bme280 | Chip::Bmp280) => &["VDD", "GND", "SCL", "SDA", "SDO", "CSB", "VDDIO"],
            I2cKind::Chip(Chip::Pca9685) => &[
                "VDD", "VSS", "SCL", "SDA", "A0", "A1", "A2", "A3", "A4", "A5", "OE", "LED0", "LED1", "LED2", "LED3", "LED4", "LED5", "LED6", "LED7", "LED8",
                "LED9", "LED10", "LED11", "LED12", "LED13", "LED14", "LED15",
            ],
        }
    }

    /// The lowest supply it runs on (V; the data sheets').
    fn vmin(self) -> f64 {
        match self {
            I2cKind::Sht31 => SHT_VMIN,
            I2cKind::Eeprom { vmin, .. } => vmin,
            I2cKind::Chip(Chip::Mcp4725) => 2.7,
            I2cKind::Chip(Chip::Ads1115 | Chip::Ads1015) => 2.0,
            I2cKind::Chip(Chip::Mcp23017 | Chip::Mcp23008) => 1.8,
            I2cKind::Chip(Chip::Ds1307) => 4.5,
            I2cKind::Chip(Chip::Ds3231) => 2.3,
            I2cKind::Chip(Chip::Ina219 | Chip::Lm75) => 3.0,
            I2cKind::Chip(Chip::Ina226 | Chip::Mcp3421 | Chip::Mcp9808) => 2.7,
            I2cKind::Chip(Chip::Tmp102) => 1.4,
            I2cKind::Chip(Chip::Tmp117) => 1.7,
            I2cKind::Chip(Chip::Veml7700) => 2.5,
            I2cKind::Chip(Chip::Bh1750) => 2.4,
            I2cKind::Chip(Chip::Bme280 | Chip::Bmp280) => 1.71,
            I2cKind::Chip(Chip::Pca9685) => 2.3,
        }
    }

    /// The highest supply it stands (V): the sensors of the phones' kind are dead at 5 V.
    fn vmax(self) -> f64 {
        match self {
            I2cKind::Chip(Chip::Bh1750) => 4.5,
            I2cKind::Chip(Chip::Tmp102 | Chip::Veml7700) => 4.0,
            I2cKind::Chip(Chip::Bme280 | Chip::Bmp280) => 4.25,
            _ => SHT_VMAX,
        }
    }
}

/// A part on the I2C bus (`I2cKind`): the nets of its pins, and the real chips whose I2C bus it is on (the board's refdes and the
/// address it answers at).
pub struct I2cSensor {
    pub refdes: String,
    pub kind: I2cKind,
    /// What it keeps without its supply, as a chip last left it (an EEPROM's bytes, a clock's registers; empty: as new), and the count of
    /// its changes then.
    pub bytes: Vec<u8>,
    writes: u32,
    /// What a register part last did to its pins (`Avr::chip_out`), set on the circuit when it changes.
    did: Option<[f64; avr_sim::CHIP_OUT]>,
    nets: Vec<Option<String>>,
    pub on: Vec<(String, u8)>,
}

/// The lowest supply an SHT3x runs on, and the most it is given before it is taken for dead (its rating, 5.5 V, is the watch's).
const SHT_VMIN: f64 = 2.15;
const SHT_VMAX: f64 = 6.0;
/// The air pressure the sensors measure (Pa; the standard atmosphere).
const PRESSURE: f64 = 101_325.0;

/// A net's voltage now (ground 0 V, a pin on no net 0 V).
pub(super) fn net_volts(run: &TranRun, net: &Option<String>) -> f64 {
    match net.as_deref() {
        Some(n) if is_ground(n) => 0.0,
        Some(n) => run.voltage(n).unwrap_or(0.0),
        None => 0.0,
    }
}

impl I2cSensor {
    /// Its supply now (V).
    fn supply(&self, run: &TranRun) -> f64 {
        net_volts(run, &self.nets[0]) - net_volts(run, &self.nets[1])
    }

    fn powered(&self, run: &TranRun) -> bool {
        (self.kind.vmin()..=self.kind.vmax()).contains(&self.supply(run))
    }

    /// Whether it answers on its bus: powered, and SDA and SCL held high (pulled up) between the transfers.
    fn answers(&self, run: &TranRun) -> bool {
        let (gnd, scl, sda) = (&self.nets[1], &self.nets[2], &self.nets[3]);
        let v = self.supply(run);
        let high = |n: &Option<String>| net_volts(run, n) - net_volts(run, gnd) > 0.7 * v;
        // a pin that has to be tied high for the part to answer: the port expander's RESET, the light sensor's DVI, the BME280's CSB (I2C and
        // not SPI)
        let tied = match self.kind {
            I2cKind::Chip(Chip::Mcp23017 | Chip::Mcp23008) => self.high(run, 7),
            I2cKind::Chip(Chip::Bh1750) => self.high(run, 5),
            I2cKind::Chip(Chip::Bme280 | Chip::Bmp280) => self.high(run, 5) && self.high(run, 6),
            _ => true,
        };
        self.powered(run) && high(sda) && high(scl) && tied
    }

    /// What a register part's pins see of the circuit now (`Avr::set_chip`).
    fn sees(&self, run: &TranRun, chip: Chip, room_c: f64, humidity: f64) -> Vec<f64> {
        let gnd = net_volts(run, &self.nets[1]);
        let volts = |k: usize| net_volts(run, &self.nets[k]) - gnd;
        match chip {
            Chip::Ads1115 | Chip::Ads1015 => (5..9).map(|k| net_volts(run, &self.nets[k]) - gnd).chain([self.supply(run)]).collect(),
            Chip::Mcp23017 => (8..24).chain([7]).map(|k| f64::from(u8::from(self.high(run, k)))).collect(),
            // (the second port, which it has not, low; then RESET)
            Chip::Mcp23008 => (0..17).map(|k| if (8..16).contains(&k) { 0.0 } else { f64::from(u8::from(self.high(run, if k == 16 { 7 } else { 8 + k }))) }).collect(),
            Chip::Ds3231 | Chip::Lm75 | Chip::Tmp102 | Chip::Tmp117 | Chip::Mcp9808 => vec![room_c],
            Chip::Mcp3421 => vec![volts(4) - volts(5)],
            // the INA219 measures the bus at IN-, the INA226 at a pin of its own
            Chip::Ina219 => vec![volts(6) - volts(7), volts(7)],
            Chip::Ina226 => vec![volts(6) - volts(7), volts(8)],
            Chip::Bh1750 => vec![volts(6) * 1000.0],
            Chip::Veml7700 => vec![volts(4) * 1000.0],
            Chip::Bme280 | Chip::Bmp280 => vec![room_c, humidity, PRESSURE],
            Chip::Mcp4725 | Chip::Ds1307 | Chip::Pca9685 => vec![],
        }
    }

    /// What a register part does to its pins now, put on the sources and resistances of its model (`I2C_...`).
    fn act(&mut self, run: &mut TranRun, chip: Chip, out: Option<[f64; avr_sim::CHIP_OUT]>) {
        let Some(mut out) = out else { return };
        let vdd = self.supply(run);
        if !self.powered(run) {
            // without its supply its pins let go
            out = [0.0; avr_sim::CHIP_OUT];
            if matches!(chip, Chip::Mcp23017 | Chip::Mcp23008) {
                (out[16], out[17]) = (2.0, 2.0);
            } else if matches!(chip, Chip::Ds1307 | Chip::Ds3231) {
                out[0] = 1.0;
            }
        } else if chip == Chip::Pca9685 && self.high(run, 10) {
            // OE high: all low
            out[..16].fill(0.0);
        }
        if self.did == Some(out) {
            return;
        }
        let was = self.did.replace(out);
        let name = |s: &str| format!("{}.{s}", self.refdes);
        match chip {
            Chip::Mcp4725 => {
                run.set_source(&name("Vcode"), Waveform::Dc(out[0]));
                // powered down: the amplifier lets go and a resistor to ground stays
                run.set_resistance(&name("Rout"), if out[1] == 0.0 { 1.0 } else { 1e9 });
                run.set_resistance(&name("Rpd"), [1e9, 1e3, 1e5, 5e5][out[1] as usize & 3]);
            }
            Chip::Ads1115 | Chip::Ads1015 | Chip::Ina226 | Chip::Lm75 | Chip::Tmp102 | Chip::Tmp117 | Chip::Mcp9808 => {
                run.set_source(&name("Valert"), Waveform::Dc(out[0]));
            }
            Chip::Ina219 | Chip::Bh1750 | Chip::Bme280 | Chip::Bmp280 | Chip::Mcp3421 | Chip::Veml7700 => {}
            Chip::Pca9685 => {
                // another frequency, or the drive turned round, sets them all again
                let now = run.time();
                for k in (0..16).filter(|k| was.is_none_or(|w| w[*k] != out[*k] || w[16..] != out[16..])) {
                    let d = out[k];
                    let wave = if d <= 0.0 || d >= 1.0 { Waveform::Dc(d.round() * vdd) } else { pulses(now, d, out[16], vdd) };
                    run.set_source(&name(&format!("Vp{k}")), wave);
                    // an open drain that is high all the time lets go
                    run.set_resistance(&name(&format!("Rp{k}")), if out[17] == 1.0 || d < 1.0 { 30.0 } else { PIN_INPUT_OHM });
                }
            }
            Chip::Mcp23017 | Chip::Mcp23008 => {
                let small = chip == Chip::Mcp23008;
                for k in (0..18).filter(|k| was.is_none_or(|w| w[*k] != out[*k])).filter(|k| !small || *k < 8 || *k == 16) {
                    let pin = if small { if k < 8 { format!("GP{k}") } else { "INT".to_string() } } else if k < 16 { format!("GP{}{}", if k < 8 { 'A' } else { 'B' }, k % 8) } else { format!("INT{}", if k == 16 { 'A' } else { 'B' }) };
                    // the port pins: 0 an input, 1 pulled up, 2 low, 3 high; the interrupt pins: 0 low, 1 high, 2 let go
                    let (v, r) = match (k < 16, out[k] as u8) {
                        (true, 0) | (false, 2) => (0.0, PIN_INPUT_OHM),
                        (true, 1) => (vdd, 67e3),
                        (true, 2) | (false, 0) => (0.0, 40.0),
                        _ => (vdd, 100.0),
                    };
                    run.set_source(&name(&format!("Vp{pin}")), Waveform::Dc(v));
                    run.set_resistance(&name(&format!("Rp{pin}")), r);
                }
            }
            Chip::Ds1307 | Chip::Ds3231 => {
                // open drain: 1 pulls the pin down
                let now = run.time();
                run.set_source(&name("Vsqw"), if out[1] > 0.0 { pulses(now, 0.5, out[1], 1.0) } else { Waveform::Dc(1.0 - out[0]) });
                if chip == Chip::Ds3231 {
                    run.set_source(&name("V32k"), if out[2] > 0.0 { pulses(now, 0.5, 32768.0, 1.0) } else { Waveform::Dc(0.0) });
                }
            }
        }
    }

    /// Whether its pin `k` (of `nets`) is high now.
    fn high(&self, run: &TranRun, k: usize) -> bool {
        let g = net_volts(run, &self.nets[1]);
        self.nets[k].is_some() && net_volts(run, &self.nets[k]) - g > 0.5 * (net_volts(run, &self.nets[0]) - g)
    }

    /// Where an address pin goes: 0 GND, 1 the supply, 2 SDA, 3 SCL.
    fn four_ways(&self, run: &TranRun, k: usize) -> u8 {
        match &self.nets[k] {
            n if n.is_some() && *n == self.nets[3] => 2,
            n if n.is_some() && *n == self.nets[2] => 3,
            _ => u8::from(self.high(run, k)),
        }
    }

    /// The number its pins A0, A1, A2 make.
    fn pins_of_address(&self, run: &TranRun) -> u8 {
        (0..3).map(|k| u8::from(self.high(run, 4 + k)) << k).sum()
    }

    /// The address it answers at: an SHT31's 0x45 with ADR high, else 0x44; an EEPROM's 0x50 and its A0..A2 ...
    fn address(&self, run: &TranRun) -> u8 {
        match self.kind {
            I2cKind::Sht31 => 0x44 + u8::from(self.high(run, 4)),
            I2cKind::Eeprom { any: true, .. } => 0x50,
            I2cKind::Eeprom { .. } => 0x50 + self.pins_of_address(run),
            I2cKind::Chip(Chip::Mcp4725) => 0x60 + u8::from(self.high(run, 4)),
            // ADDR on GND, VDD, SDA or SCL
            I2cKind::Chip(Chip::Ads1115 | Chip::Ads1015 | Chip::Tmp102 | Chip::Tmp117) => 0x48 + self.four_ways(run, 4),
            I2cKind::Chip(Chip::Mcp23017 | Chip::Mcp23008) => 0x20 + self.pins_of_address(run),
            // (the MCP3421's as it is sold most; the address is made into the chip)
            I2cKind::Chip(Chip::Ds1307 | Chip::Ds3231 | Chip::Mcp3421) => 0x68,
            // each of A0 and A1 on GND, VS, SDA or SCL
            I2cKind::Chip(Chip::Ina219 | Chip::Ina226) => 0x40 | self.four_ways(run, 5) << 2 | self.four_ways(run, 4),
            I2cKind::Chip(Chip::Lm75) => 0x48 + self.pins_of_address(run),
            I2cKind::Chip(Chip::Mcp9808) => 0x18 + self.pins_of_address(run),
            I2cKind::Chip(Chip::Veml7700) => 0x10,
            I2cKind::Chip(Chip::Bh1750) => if self.high(run, 4) { 0x5C } else { 0x23 },
            I2cKind::Chip(Chip::Bme280 | Chip::Bmp280) => 0x76 + u8::from(self.high(run, 4)),
            I2cKind::Chip(Chip::Pca9685) => 0x40 + (0..6).map(|k| u8::from(self.high(run, 4 + k)) << k).sum::<u8>(),
        }
    }
}

/// A microcontroller board on the breadboard and its sketch: the machine running it (None when the sketch does not compile: the
/// sketch box says why), and the net of each of its pins D0..D13, A0..A7 on the board. A board whose sketch is built by
/// arduino-cli runs the chip's real instructions instead (`real`, W5 (b)): `waiting` until the build is done.
pub struct Mcu {
    pub refdes: String,
    /// Which board (Nano, Mega): its pins' numbers and names, the chip the real instructions run on.
    pub board: sim_core::sketch::Board,
    pub machine: Option<sim_core::sketch::Machine>,
    pub(super) nets: Vec<Option<String>>,
    pub real: Option<avr_sim::Board>,
    /// The real chip is waiting for its program (being built); the pins are inputs meanwhile.
    pub waiting: bool,
    /// The run's time when the real chip started (its own time counts from 0).
    real_from: f64,
    /// What the real chip's pins do now (set on the circuit when they change).
    drives: Vec<sim_core::sketch::Drive>,
    /// The nets of its supply pins (VCC, GND) when it has no USB of its own (the ATtiny85): it runs only while they are given
    /// `MCU_VMIN` or more.
    supply: Option<[Option<String>; 2]>,
    /// When its supply went away (None while it runs).
    off_at: Option<f64>,
}

/// The lowest supply a chip without USB runs on (the ATtiny85V's 1.8 V).
const MCU_VMIN: f64 = 1.8;

/// The chip and pins avr-sim runs for a board.
fn avr_board(b: sim_core::sketch::Board) -> &'static avr_sim::BoardDef {
    match b {
        sim_core::sketch::Board::Nano => &avr_sim::NANO,
        sim_core::sketch::Board::Mega => &avr_sim::MEGA,
        sim_core::sketch::Board::Uno | sim_core::sketch::Board::Mega328 => &avr_sim::UNO,
        sim_core::sketch::Board::Tiny85 => &avr_sim::TINY85,
        // never asked for: `Board::has_real_chip` keeps the Pico 2 to circuitCad's reading
        sim_core::sketch::Board::Pico2 => unreachable!("the Pico 2 has no real chip here"),
    }
}

/// The circuit as a running sketch sees it: a pin's voltage is its net's now, a pin's drive sets the source and the resistance
/// behind it inside the board's model (`ARDUINO_NANO`, `ARDUINO_MEGA`: `VpD13` and `RpD13`).
struct RunIo<'a> {
    run: &'a mut TranRun,
    refdes: &'a str,
    board: sim_core::sketch::Board,
    nets: &'a [Option<String>],
}

/// The resistance behind a pin: an output, an input (the pull-up is the board's: `Board::pullup_ohm`).
const PIN_OUT_OHM: f64 = 25.0;
const PIN_INPUT_OHM: f64 = 1e9;

/// Pulses between 0 and the supply from `now`: High for `duty` of each period of `hz` (edges a thousandth of the period).
fn pulses(now: f64, duty: f64, hz: f64, vcc: f64) -> Waveform {
    let per = 1.0 / hz.max(1.0);
    let edge = per * 1e-3;
    let pw = (duty.clamp(0.0, 1.0) * per - edge).max(0.0);
    Waveform::Pulse { v1: 0.0, v2: vcc, td: now, tr: edge, tf: edge, pw, per }
}

impl sim_core::sketch::Io for RunIo<'_> {
    fn volts(&self, pin: u8) -> f64 {
        net_volts(self.run, self.nets.get(pin as usize).unwrap_or(&None))
    }
    fn drive(&mut self, pin: u8, d: sim_core::sketch::Drive) {
        use sim_core::sketch::Drive;
        let (name, vcc) = (self.board.pin_name(pin), self.board.vcc());
        let (wave, r) = match d {
            Drive::Input => (Waveform::Dc(0.0), PIN_INPUT_OHM),
            Drive::Pullup => (Waveform::Dc(vcc), self.board.pullup_ohm()),
            Drive::Out(x) => (Waveform::Dc(x.clamp(0.0, 1.0) * vcc), PIN_OUT_OHM),
            // the pulses themselves from now on (an LED lights for that share of the time; an RC smooths them to the average)
            Drive::Pwm { duty, hz } => (pulses(self.run.time(), duty, hz, vcc), PIN_OUT_OHM),
        };
        self.run.set_source(&format!("{}.Vp{name}", self.refdes), wave);
        self.run.set_resistance(&format!("{}.Rp{name}", self.refdes), r);
    }
}

impl Live {
    /// Starts the run on `circuit`. `currents`: the elements whose current is read (the LEDs); `switches`: from
    /// `SchEditor::live_switches`; `knobs`: the parts whose DC voltage may be turned (the ones that are DC sources in the circuit)
    /// and the potentiometers (the ones whose two halves `.A` and `.B` are in the circuit).
    pub fn start(circuit: sim_core::Circuit, currents: &[String], switches: Vec<(String, String, bool)>, knobs: &[String]) -> Live {
        let resistance = |name: String| circuit.elements.iter().find_map(|e| match e {
            sim_core::Element::Resistor { name: n, r, .. } if *n == name => Some(*r),
            _ => None,
        });
        let mut knobs_found: Vec<Knob> = circuit
            .elements
            .iter()
            .filter_map(|e| match e {
                sim_core::Element::VSource { name, wave: Waveform::Dc(v), .. } if knobs.contains(name) => Some(Knob { refdes: name.clone(), nominal: *v, value: *v, pot: None }),
                _ => None,
            })
            .collect();
        for k in knobs {
            if let (Some(a), Some(b)) = (resistance(format!("{k}.A")), resistance(format!("{k}.B"))) {
                let pos = a / (a + b);
                knobs_found.push(Knob { refdes: k.clone(), nominal: pos, value: pos, pot: Some(a + b) });
            }
        }
        let knobs = knobs_found;
        let mut me = Live {
            run: None,
            circuit: circuit.clone(),
            error: None,
            speed: 1.0,
            last_frame: None,
            behind: false,
            volts: BTreeMap::new(),
            currents: BTreeMap::new(),
            switches: switches.into_iter().map(|(refdes, source, push)| Switch { refdes, source, push, on: false }).collect(),
            knobs,
            held: None,
            probe: None,
            trace: VecDeque::new(),
            mcus: vec![],
            sensors: vec![],
            parts: vec![],
            room_c: 25.0,
            humidity: 50.0,
            pending_supply: BTreeMap::new(),
            servos: vec![],
            servo_time: 0.0,
        };
        let wanted: Vec<String> = currents.iter().map(|n| format!("I({n})")).collect();
        let keep = |n: &str| n.starts_with("V(") || wanted.iter().any(|w| w.eq_ignore_ascii_case(n));
        // the largest step: a millisecond keeps a blinker's RC smooth; the error control takes smaller steps where it must
        match TranRun::start(&circuit, &TranSettings { tstop: SIM_STOP, tstep: 1e-3, uic: false }, Some(&keep)) {
            Ok(run) => me.run = Some(run),
            Err(e) => me.error = Some(format!("動かせませんでした: {e}")),
        }
        me.read_now();
        me
    }

    /// A microcontroller board with its sketch (or why it does not compile) and its pins' nets (D0..D13, A0..A7); its `setup` runs
    /// at once.
    pub fn add_mcu(&mut self, refdes: String, board: sim_core::sketch::Board, sketch: Result<sim_core::sketch::Sketch, sim_core::sketch::SketchError>, nets: Vec<Option<String>>) {
        let machine = sketch.ok().map(sim_core::sketch::Machine::new);
        let supply = self.pending_supply.remove(&refdes);
        let drives = vec![sim_core::sketch::Drive::Input; board.pins()];
        self.mcus.push(Mcu { refdes, board, machine, nets, real: None, waiting: false, real_from: 0.0, drives, supply, off_at: None });
        self.run_mcus();
        self.read_now();
    }

    /// A board that runs its program as the chip's real instructions (W5 (b)); it waits (pins as inputs) until `give_program`.
    pub fn add_real_mcu(&mut self, refdes: String, board: sim_core::sketch::Board, nets: Vec<Option<String>>) {
        let drives = vec![sim_core::sketch::Drive::Input; board.pins()];
        let supply = self.pending_supply.remove(&refdes);
        self.mcus.push(Mcu { refdes, board, machine: None, nets, real: None, waiting: true, real_from: 0.0, drives, supply, off_at: None });
    }

    /// The nets of a board's supply pins (VCC, GND; `Board::supply_pins`): it stops while they are not powered. Given before the
    /// board is added (so that its `setup` waits for the supply too).
    pub fn set_supply(&mut self, refdes: &str, vcc: Option<String>, gnd: Option<String>) {
        self.pending_supply.insert(refdes.to_string(), [vcc, gnd]);
    }

    /// A part on the I2C bus and the nets of its pins (`I2cKind::pins`): a real chip whose SDA and SCL are on its SCL and SDA reads it
    /// (from when its program starts). `bytes`: what an EEPROM holds already.
    pub fn add_i2c(&mut self, refdes: String, kind: I2cKind, nets: Vec<Option<String>>, bytes: Vec<u8>) {
        self.sensors.push(I2cSensor { refdes, kind, bytes, writes: 0, did: None, nets, on: vec![] });
    }

    /// The program of a waiting board has been built: the chip starts now (from its reset). An image the chip cannot take leaves it
    /// waiting no more, with the reason.
    pub fn give_program(&mut self, refdes: &str, image: &avr_sim::Image) -> Result<(), String> {
        let now = self.time();
        let Some(m) = self.mcus.iter_mut().find(|m| m.refdes == refdes && m.waiting) else { return Ok(()) };
        m.waiting = false;
        let mut chip = avr_sim::Board::new(avr_board(m.board), image)?;
        // the sensors on its I2C bus answer it
        let (sda, scl) = m.board.i2c_pins();
        let bus = (m.nets.get(sda as usize).cloned().flatten(), m.nets.get(scl as usize).cloned().flatten());
        if let (Some(run), (Some(sda), Some(scl))) = (self.run.as_ref(), bus) {
            for s in &mut self.sensors {
                if s.nets[3].as_deref() == Some(sda.as_str()) && s.nets[2].as_deref() == Some(scl.as_str()) {
                    let addr = s.address(run);
                    let added = match s.kind {
                        I2cKind::Sht31 => chip.avr.add_sht3x(addr),
                        I2cKind::Eeprom { size, page, any, .. } => chip.avr.add_eeprom(addr, any, size, page, &s.bytes),
                        I2cKind::Chip(c) => chip.avr.add_chip(c, addr, &s.bytes),
                    };
                    if added {
                        s.on.push((m.refdes.clone(), addr));
                    }
                }
            }
        }
        pin_parts::attach(&mut self.parts, m, &mut chip, &self.circuit);
        m.real = Some(chip);
        m.real_from = now;
        self.run_mcus();
        self.read_now();
        Ok(())
    }

    /// The sketches whose time has come run on (at the run's time now).
    fn run_mcus(&mut self) {
        let Some(run) = self.run.as_mut() else { return };
        let now = run.time();
        let (sensors, parts, room, rh) = (&mut self.sensors, &mut self.parts, self.room_c, self.humidity);
        for m in &mut self.mcus {
            // a chip without its supply stands still, its pins let go (its time stops: it goes on from there when powered)
            if let Some([vcc, gnd]) = &m.supply
                && net_volts(run, vcc) - net_volts(run, gnd) < MCU_VMIN
            {
                use sim_core::sketch::{Drive, Io};
                let mut io = RunIo { run, refdes: &m.refdes, board: m.board, nets: &m.nets };
                for (pin, d) in m.drives.iter_mut().enumerate() {
                    if *d != Drive::Input {
                        *d = Drive::Input;
                        io.drive(pin as u8, Drive::Input);
                    }
                }
                if let Some(machine) = m.machine.as_ref() {
                    for (pin, d) in machine.drives.iter().enumerate() {
                        if *d != Drive::Input {
                            io.drive(pin as u8, Drive::Input);
                        }
                    }
                }
                if let Some(chip) = m.real.as_ref() {
                    m.real_from = now - chip.avr.time();
                }
                m.off_at.get_or_insert(now);
                continue;
            }
            // powered again: the sketch's waits move on by the time it stood, its pins as it left them
            if let Some(off) = m.off_at.take()
                && let Some(machine) = m.machine.as_mut()
            {
                use sim_core::sketch::Io;
                machine.delay_by(now - off);
                let mut io = RunIo { run, refdes: &m.refdes, board: m.board, nets: &m.nets };
                for (pin, d) in machine.drives.iter().enumerate() {
                    io.drive(pin as u8, *d);
                }
            }
            if let Some(machine) = m.machine.as_mut() {
                machine.run(now, &mut RunIo { run, refdes: &m.refdes, board: m.board, nets: &m.nets });
            }
            if let Some(nano) = m.real.as_mut() {
                use sim_core::sketch::{Drive, Io};
                for s in sensors.iter() {
                    for (_, addr) in s.on.iter().filter(|(r, _)| *r == m.refdes) {
                        match s.kind {
                            I2cKind::Sht31 => nano.avr.set_sht3x(*addr, s.answers(run), room, rh),
                            I2cKind::Eeprom { .. } => nano.avr.set_eeprom(*addr, s.answers(run), s.high(run, 7)),
                            I2cKind::Chip(c) => nano.avr.set_chip(*addr, s.powered(run), s.answers(run), &s.sees(run, c, room, rh)),
                        }
                    }
                }
                pin_parts::give(parts, &m.refdes, nano, run, room, rh);
                let mut io = RunIo { run, refdes: &m.refdes, board: m.board, nets: &m.nets };
                // the chip runs to now with the circuit's voltages as they are; what its pins did on the way drives the next step
                let volts: Vec<f64> = (0..m.board.pins() as u8).map(|p| io.volts(p)).collect();
                let outs = nano.advance(now - m.real_from, |p| volts[p as usize]);
                for (pin, o) in outs.iter().enumerate() {
                    let d = match *o {
                        avr_sim::PinOut::Input => Drive::Input,
                        avr_sim::PinOut::Pullup => Drive::Pullup,
                        avr_sim::PinOut::Out(x) => Drive::Out(x),
                        avr_sim::PinOut::Pwm { duty, hz } => Drive::Pwm { duty, hz },
                    };
                    if m.drives[pin] != d {
                        m.drives[pin] = d;
                        io.drive(pin as u8, d);
                    }
                }
                pin_parts::take(parts, &m.refdes, nano, run);
                // what an EEPROM or a clock was given stays in it, and a register part moves its pins
                for s in sensors.iter_mut().filter(|s| s.kind != I2cKind::Sht31) {
                    let Some(addr) = s.on.iter().find(|(r, _)| *r == m.refdes).map(|(_, a)| *a) else { continue };
                    let chip = if let I2cKind::Chip(c) = s.kind { Some(c) } else { None };
                    let kept = if chip.is_some() { nano.avr.chip_mem(addr) } else { nano.avr.eeprom(addr) };
                    if let Some((bytes, writes)) = kept
                        && writes != s.writes
                    {
                        s.writes = writes;
                        s.bytes = bytes.to_vec();
                    }
                    if let Some(c) = chip {
                        s.act(run, c, nano.avr.chip_out(addr));
                    }
                }
            }
        }
    }

    /// When the next sketch wakes from its `delay` (None with no sketch running).
    fn next_wake(&self) -> Option<f64> {
        // a real chip runs all the time: it wants the circuit's turn every step (now: the step of a millisecond)
        let real = self.mcus.iter().any(|m| m.real.as_ref().is_some_and(|n| n.avr.stopped().is_none())).then(|| self.time());
        self.mcus.iter().filter_map(|m| m.machine.as_ref().filter(|x| x.error.is_none()).map(|x| x.waiting_until())).chain(real).reduce(f64::min)
    }

    pub fn time(&self) -> f64 {
        self.run.as_ref().map_or(0.0, |r| r.time())
    }

    pub fn voltage(&self, net: &str) -> Option<f64> {
        self.volts.iter().find(|(n, _)| n.eq_ignore_ascii_case(net)).map(|(_, v)| *v)
    }

    /// The element `name` of the running circuit (how a burnt part fails depends on what it is).
    pub fn element(&self, name: &str) -> Option<&sim_core::Element> {
        self.circuit.elements.iter().find(|e| e.name() == name)
    }

    /// The operating point now (for the rating check while it runs).
    pub fn snapshot(&self) -> Option<sim_core::DcResult> {
        self.run.as_ref().map(|r| r.snapshot())
    }

    /// What each part puts into each node now (`sim_core::part_currents`), for the moving dots.
    pub fn part_currents(&self) -> Option<std::collections::BTreeMap<String, Vec<f64>>> {
        Some(sim_core::part_currents(&self.circuit, &self.snapshot()?))
    }

    /// The node of a net (or of a pin's wire, `R1.1.wire`) in the running circuit.
    pub fn node_of(&self, name: &str) -> Option<usize> {
        self.circuit.find_node(name)
    }

    pub fn current(&self, element: &str) -> Option<f64> {
        self.currents.get(element).copied()
    }

    /// The scope's net (its trace starts again when it changes).
    pub fn set_probe(&mut self, net: Option<String>) {
        if self.probe != net {
            self.probe = net;
            self.trace.clear();
        }
    }

    pub fn trace(&self) -> (Vec<f64>, Vec<f64>) {
        self.trace.iter().copied().unzip()
    }

    fn set_switch(&mut self, i: usize, on: bool) {
        let Some(s) = self.switches.get_mut(i) else { return };
        if s.on == on {
            return;
        }
        s.on = on;
        let src = s.source.clone();
        if let Some(r) = self.run.as_mut() {
            r.set_source(&src, Waveform::Dc(if on { 1.0 } else { 0.0 }));
        }
    }

    /// The mouse pressed on switch `i`: a push button closes while held, a slide switch moves its lever.
    pub fn press(&mut self, i: usize) {
        match self.switches.get(i).map(|s| s.push) {
            Some(true) => {
                self.held = Some(i);
                self.set_switch(i, true);
            }
            Some(false) => {
                let on = !self.switches[i].on;
                self.set_switch(i, on);
            }
            None => {}
        }
    }

    /// The mouse let go: a held push button opens.
    pub fn release(&mut self) {
        if let Some(i) = self.held.take() {
            self.set_switch(i, false);
        }
    }

    /// Turns knob `i` to `v` from now on: volts for a source, the position (0..1) for a potentiometer.
    pub fn set_knob(&mut self, i: usize, v: f64) {
        let Some(k) = self.knobs.get_mut(i) else { return };
        if k.value == v {
            return;
        }
        k.value = v;
        let (name, pot) = (k.refdes.clone(), k.pot);
        if let Some(r) = self.run.as_mut() {
            match pot {
                Some(total) => {
                    let (a, b) = sch_core::pot_split(total, v);
                    r.set_resistance(&format!("{name}.A"), a);
                    r.set_resistance(&format!("{name}.B"), b);
                }
                None => {
                    r.set_source(&name, Waveform::Dc(v));
                }
            }
        }
    }

    pub fn knob_index(&self, refdes: &str) -> Option<usize> {
        self.knobs.iter().position(|k| k.refdes == refdes)
    }

    pub fn switch_index(&self, refdes: &str) -> Option<usize> {
        self.switches.iter().position(|s| s.refdes == refdes)
    }

    /// One frame: the run follows the clock of the screen (`now`, seconds) at the chosen speed.
    pub fn frame(&mut self, now: f64) {
        let dt = self.last_frame.map_or(0.0, |t| (now - t).clamp(0.0, 0.25));
        self.last_frame = Some(now);
        self.advance(dt * self.speed);
    }

    /// Solves `span` simulated seconds on (in pieces, stopping when the frame's budget is spent).
    pub fn advance(&mut self, span: f64) {
        let Some(run) = self.run.as_mut() else { return };
        if span <= 0.0 {
            return;
        }
        let started = std::time::Instant::now();
        let target = run.time() + span;
        if target > run.stop_time() {
            run.extend(target * 2.0);
        }
        self.behind = false;
        // with sketches: solved from one wake to the next, the sketches run at each (at most a millisecond apart, so a sketch
        // without delay still sees the circuit move)
        if self.next_wake().is_some() {
            while self.run.as_ref().is_some_and(|r| r.time() < target - 1e-12) {
                let now = self.run.as_ref().unwrap().time();
                let wake = self.next_wake().unwrap_or(target);
                let next = if wake > now + 1e-9 { wake.min(target) } else { (now + 1e-3).min(target) };
                if let Err(e) = self.run.as_mut().unwrap().advance_to(next) {
                    self.error = Some(format!("計算が止まりました: {e}"));
                    self.run = None;
                    return;
                }
                self.run_mcus();
                if started.elapsed().as_secs_f64() > FRAME_BUDGET {
                    self.behind = true;
                    break;
                }
            }
            self.read_now();
            return;
        }
        let Some(run) = self.run.as_mut() else { return };
        let pieces = 4;
        for k in 1..=pieces {
            let t = run.time() + (target - run.time()) / (pieces - k + 1) as f64;
            if let Err(e) = run.advance_to(t) {
                self.error = Some(format!("計算が止まりました: {e}"));
                self.run = None;
                return;
            }
            if k < pieces && started.elapsed().as_secs_f64() > FRAME_BUDGET {
                self.behind = true;
                break;
            }
        }
        self.read_now();
    }

    /// Reads the voltages and currents now, and adds the points solved on the way to the scope's trace.
    fn read_now(&mut self) {
        let Some(run) = self.run.as_mut() else { return };
        let got = run.drain();
        // what the frame shows is the average over the points solved since the last one (as an eye sees an LED driven by PWM,
        // and as a meter reads); the voltages that were not kept are the ones now
        let mean = |values: &[f64]| average(&got.time, values);
        self.currents.clear();
        for s in &got.signals {
            if let (Some(name), Some(v)) = (s.name.strip_prefix("I(").and_then(|n| n.strip_suffix(')')), mean(&s.values)) {
                self.currents.insert(name.to_string(), v);
            }
        }
        // the LEDs a display driver scans, worked out beside the circuit
        for (name, i) in self.parts.iter().flat_map(|p| &p.lights) {
            self.currents.insert(name.clone(), *i);
        }
        self.volts = run.voltages().into_iter().collect();
        for s in &got.signals {
            if let (Some(name), Some(v)) = (s.name.strip_prefix("V(").and_then(|n| n.strip_suffix(')')), mean(&s.values))
                && let Some(slot) = self.volts.get_mut(name)
            {
                *slot = v;
            }
        }
        if let Some(p) = &self.probe {
            let want = format!("V({p})");
            if let Some(sig) = got.signals.iter().find(|s| s.name.eq_ignore_ascii_case(&want)) {
                // at most a few hundred points a frame: the screen has no more pixels than that
                let step = (got.time.len() / 200).max(1);
                for (k, (t, v)) in got.time.iter().zip(&sig.values).enumerate() {
                    if k % step == 0 || k + 1 == got.time.len() {
                        self.trace.push_back((*t, *v));
                    }
                }
            } else if is_ground(p) {
                self.trace.push_back((run.time(), 0.0));
            }
            let from = run.time() - SCOPE_SPAN * self.speed;
            while self.trace.front().is_some_and(|(t, _)| *t < from) {
                self.trace.pop_front();
            }
        }
        self.step_servos();
    }

    /// A servo (`MICRO_SERVO`) and the nets of its GND, V+, SIG: its shaft turns to the angle its pulses ask for.
    pub fn add_servo(&mut self, refdes: String, nets: [Option<String>; 3]) {
        self.servos.push(Servo { refdes, nets, angle: SERVO_START, target: None, powered: false });
        self.read_now();
    }

    /// The pulses on a net from a microcontroller's pin driving it: their width (s) and how many a second.
    fn pulses_on(&self, net: &str) -> Option<(f64, f64)> {
        use sim_core::sketch::Drive;
        let on = |n: &Option<String>| n.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(net));
        // a PWM chip's output, told over I2C
        let told = self.sensors.iter().filter(|s| s.kind == I2cKind::Chip(Chip::Pca9685)).find_map(|s| {
            let (out, k) = (s.did?, s.nets[11..].iter().position(on)?);
            (out[k] > 0.0 && out[k] < 1.0).then(|| (out[k] / out[16], out[16]))
        });
        told.or_else(|| self.mcus.iter().find_map(|m| {
            let pin = m.nets.iter().position(on)?;
            let drive = if m.real.is_some() { m.drives.get(pin)? } else { m.machine.as_ref()?.drives.get(pin)? };
            match *drive {
                Drive::Pwm { duty, hz } if hz > 0.0 => Some((duty / hz, hz)),
                _ => None,
            }
        }))
    }

    /// The servos move towards their pulses' angles by the circuit's time since the last frame.
    fn step_servos(&mut self) {
        let now = self.time();
        let dt = (now - self.servo_time).max(0.0);
        self.servo_time = now;
        for k in 0..self.servos.len() {
            let [gnd, vp, sig] = self.servos[k].nets.clone();
            let v = |n: &Option<String>| match n.as_deref() {
                Some(n) if is_ground(n) => Some(0.0),
                Some(n) => self.voltage(n),
                None => None,
            };
            let supply = v(&vp).unwrap_or(0.0) - v(&gnd).unwrap_or(0.0);
            let powered = (SERVO_VMIN..=SERVO_VMAX).contains(&supply);
            let target = sig.as_deref().and_then(|n| self.pulses_on(n)).and_then(|(w, hz)| servo_angle(w, hz));
            let s = &mut self.servos[k];
            s.powered = powered;
            s.target = target.filter(|_| powered);
            if let Some(t) = s.target {
                let step = SERVO_DEG_PER_S * dt;
                s.angle += (t - s.angle).clamp(-step, step);
            }
        }
    }
}

/// A servo on the board: its nets (GND, V+, SIG), where its shaft points (degrees, 0..180), the angle its pulses ask for (None:
/// no pulses or no supply: it stays) and whether its supply is in range.
pub struct Servo {
    pub refdes: String,
    nets: [Option<String>; 3],
    pub angle: f64,
    pub target: Option<f64>,
    pub powered: bool,
}

/// Where a servo points before it is told (the middle), its supply's range and how fast it turns (0.1 s for 60 degrees).
const SERVO_START: f64 = 90.0;
const SERVO_VMIN: f64 = 3.5;
const SERVO_VMAX: f64 = 7.2;
const SERVO_DEG_PER_S: f64 = 600.0;

/// The angle a pulse of `width` (s), `hz` times a second asks for: Arduino's Servo library's 544 us for 0 degrees, 2400 us for 180
/// (wider or narrower ones stop at the ends). None for what is no servo signal (outside 40..400 Hz, or no pulse in it).
pub fn servo_angle(width: f64, hz: f64) -> Option<f64> {
    if !(40.0..=400.0).contains(&hz) || width < 100e-6 || width > 3e-3 {
        return None;
    }
    Some(((width - 544e-6) / (2400e-6 - 544e-6) * 180.0).clamp(0.0, 180.0))
}

/// The time-weighted average of a signal over its points (trapezoids); the one point when there is only one.
fn average(time: &[f64], values: &[f64]) -> Option<f64> {
    let n = time.len().min(values.len());
    let span = if n >= 2 { time[n - 1] - time[0] } else { 0.0 };
    if span <= 0.0 {
        return values.get(n.wrapping_sub(1)).copied();
    }
    let area: f64 = (1..n).map(|k| (time[k] - time[k - 1]) * (values[k] + values[k - 1]) / 2.0).sum();
    Some(area / span)
}

fn is_ground(n: &str) -> bool {
    matches!(n.to_ascii_uppercase().as_str(), "GND" | "0" | "VSS" | "AGND" | "DGND")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The circuit as the sample's own breadboard layout joins it (the schematic's, laid out automatically).
    fn board(e: &crate::schematic::SchEditor) -> sim_core::Circuit {
        let l = sch_core::breadboard::auto_layout(&e.sch);
        e.board_circuit(&sch_core::breadboard::board_nets(&e.sch, &l), None).unwrap()
    }

    fn sample(name: &str) -> crate::schematic::SchEditor {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
        let mut e = crate::schematic::SchEditor::default();
        e.load_path(root.join(name));
        e
    }

    /// The 555 blinker blinks: run on, its LED is lit at some frames and dark at others.
    #[test]
    fn the_blinker_blinks_while_it_runs() {
        let e = sample("ne555_blinker.schjson");
        let leds: Vec<String> = e.sch.components.iter().filter(|c| c.kind == sch_core::Kind::Led).map(|c| c.refdes.clone()).collect();
        let mut live = Live::start(board(&e), &leds, e.live_switches(), &[]);
        assert!(live.error.is_none(), "{:?}", live.error);
        let (mut lit, mut dark) = (false, false);
        for _ in 0..60 {
            live.advance(0.05);
            let i = live.current(&leds[0]).unwrap_or(0.0);
            lit |= i > 2e-3;
            dark |= i < 0.2e-3;
        }
        assert!(live.time() > 2.9, "{}", live.time());
        assert!(lit && dark, "the LED should blink (lit {lit}, dark {dark})");
    }

    /// A push button is clicked on the breadboard: held down, the half adder's sum LED lights; let go, it goes dark.
    #[test]
    fn a_push_button_held_down_changes_the_circuit() {
        let e = sample("half_adder.schjson");
        let leds: Vec<String> = e.sch.components.iter().filter(|c| c.kind == sch_core::Kind::Led).map(|c| c.refdes.clone()).collect();
        let mut live = Live::start(board(&e), &leds, e.live_switches(), &[]);
        assert!(live.error.is_none(), "{:?}", live.error);
        assert!(!live.switches.is_empty());
        let lit = |l: &Live| leds.iter().filter(|d| l.current(d).unwrap_or(0.0) > 1e-3).count();
        live.advance(0.01);
        let before = lit(&live);
        live.press(0);
        live.advance(0.01);
        let pressed = lit(&live);
        assert_ne!(before, pressed, "pressing the first switch changes the LEDs");
        if live.switches[0].push {
            live.release();
            live.advance(0.01);
            assert_eq!(lit(&live), before, "let go, the button opens again");
        }
    }

    /// The light sensor's light is a source off the board: turned up while it runs, the LDR's divider moves at once.
    #[test]
    fn a_knob_turns_a_source_while_it_runs() {
        let e = sample("light_sensors.schjson");
        let l = sch_core::breadboard::auto_layout(&e.sch);
        let knobs: Vec<String> = l.off_board.iter().map(|o| o.refdes.clone()).collect();
        let mut live = Live::start(board(&e), &[], vec![], &knobs);
        assert!(live.error.is_none(), "{:?}", live.error);
        let k = live.knob_index("V2").expect("the light source V2 is a knob");
        let nets = sch_core::breadboard::board_nets(&e.sch, &l);
        let out = nets.pins.get(&("R1".to_string(), "2".to_string())).or_else(|| nets.pins.get(&("R1".to_string(), "1".to_string()))).unwrap().clone();
        live.advance(0.01);
        let dark = live.voltage(&out).unwrap();
        let (_, hi) = live.knobs[k].range().into_inner();
        live.set_knob(k, hi);
        live.advance(0.01);
        let bright = live.voltage(&out).unwrap();
        assert!((bright - dark).abs() > 0.05, "more light moves the divider: {dark} -> {bright}");
    }

    /// The scope keeps the last seconds of its net.
    #[test]
    fn the_scope_traces_its_net() {
        let e = sample("ne555_blinker.schjson");
        let mut live = Live::start(board(&e), &[], vec![], &[]);
        let net = live.volts.keys().find(|n| !n.contains('.') && !n.contains('#')).cloned().unwrap();
        live.set_probe(Some(net));
        for _ in 0..10 {
            live.advance(0.05);
        }
        let (t, v) = live.trace();
        assert!(t.len() > 10 && t.len() == v.len());
        assert!(t.windows(2).all(|w| w[1] >= w[0]));
    }

    /// Runs on for `span` of the circuit's time however long it takes: one `advance` stops at a frame's worth of the computer's
    /// time (on a slow machine, CI's, 0.5 s of a real chip is several frames).
    fn run_for(live: &mut Live, span: f64) {
        let until = live.time() + span;
        while live.time() < until - 1e-9 && live.error.is_none() {
            live.advance(until - live.time());
        }
    }

    /// The board running with its microcontroller and sketch (as the proto tab starts it).
    fn with_sketch(e: &crate::schematic::SchEditor) -> Live {
        let l = sch_core::breadboard::auto_layout(&e.sch);
        let nets = sch_core::breadboard::board_nets(&e.sch, &l);
        let leds: Vec<String> = e.sch.components.iter().filter(|c| c.kind == sch_core::Kind::Led).map(|c| c.refdes.clone()).collect();
        let pots: Vec<String> = e.sch.components.iter().filter(|c| c.kind == sch_core::Kind::Pot).map(|c| c.refdes.clone()).collect();
        // the bench supplies are knobs too (to turn a chip's supply off)
        let supplies = e.sch.components.iter().filter(|c| c.kind == sch_core::Kind::VSource).map(|c| c.refdes.clone());
        let knobs: Vec<String> = pots.into_iter().chain(supplies).collect();
        let mut live = Live::start(e.board_circuit(&nets, None).unwrap(), &leds, e.live_switches(), &knobs);
        for refdes in crate::breadboard::sketch_ui::boards(&e.sch) {
            if let Some((vcc, gnd)) = crate::breadboard::sketch_ui::supply_nets(&e.sch, &refdes, &nets) {
                live.set_supply(&refdes, vcc, gnd);
            }
            let pins = crate::breadboard::sketch_ui::pin_nets(&e.sch, &refdes, &nets);
            let board = crate::breadboard::sketch_ui::board_of(&e.sch, &refdes);
            live.add_mcu(refdes.clone(), board, sim_core::sketch::compile(&crate::breadboard::sketch_ui::sketch_of(e, &refdes), board), pins);
        }
        live
    }

    /// The Arduino blink sample: the sketch turns D13 on and off every half second, and the LED behind it follows.
    #[test]
    fn the_arduino_sketch_blinks_the_led() {
        let e = sample("arduino_blink.schjson");
        let mut live = with_sketch(&e);
        assert!(live.error.is_none(), "{:?}", live.error);
        assert_eq!(live.mcus.len(), 1);
        let mut seen = vec![];
        for _ in 0..8 {
            live.advance(0.25);
            seen.push(live.current("D1").unwrap_or(0.0) > 2e-3);
        }
        assert!(live.mcus[0].machine.as_ref().unwrap().error.is_none());
        // read every 0.25 s: on for 0.5 s, off for 0.5 s (a reading at the very moment of a change shows the state up to it)
        assert_eq!(seen, [true, true, false, false, true, true, false, false], "lit every other half second");
    }

    /// The Pico 2 sample: the Pico 2 sits on the breadboard, its sketch blinks the LED on GP15 at 3.3 V (not 5 V), and the knob on
    /// A0 (GP26, read against 3.3 V) sets the pace.
    #[test]
    fn the_pico2_blinks_at_its_own_three_volts() {
        let e = sample("pico2_blink.schjson");
        let l = sch_core::breadboard::auto_layout(&e.sch);
        assert!(l.off_board.iter().all(|o| o.refdes != "U1"), "the Pico 2 is on the board: {:?}", l.off_board);
        let mut live = with_sketch(&e);
        assert!(live.error.is_none(), "{:?}", live.error);
        assert_eq!(live.mcus[0].board, sim_core::sketch::Board::Pico2);
        // POS=30 from 3V3: about 0.3 of the way, so the pace is about 100 + 0.3 * 900 ms (or 0.7 of it, by the pot's direction)
        let mut high = 0.0_f64;
        let mut seen = vec![];
        for _ in 0..40 {
            live.advance(0.05);
            high = high.max(live.volts.get("OUT").copied().unwrap_or(0.0));
            seen.push(live.current("D1").unwrap_or(0.0) > 2e-3);
        }
        let m = live.mcus[0].machine.as_ref().unwrap();
        assert!(m.error.is_none(), "{:?}", m.error);
        assert!((3.0..3.35).contains(&high), "GP15 goes up to 3.3 V: {high}");
        let wait: i64 = m.serial.lines().next().unwrap().trim().parse().unwrap();
        assert!((300..=800).contains(&wait), "the knob's pace: {wait} ms\n{}", m.serial);
        let changes = seen.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes >= 2, "the LED blinks: {seen:?}");
    }

    /// The Arduino blocks sample: the LED is lit while the button is held, and each press is counted once on the serial monitor.
    #[test]
    fn the_blocks_sketch_counts_the_presses() {
        let e = sample("arduino_blocks.schjson");
        // the sketch is saved as the code of its blocks, and reads back as them
        let text = crate::breadboard::sketch_ui::sketch_of(&e, "U1");
        assert!(e.sketch_blocks.contains("U1"));
        assert!(sim_core::sketch::blocks::from_code(&text).is_ok(), "{text}");
        let mut live = with_sketch(&e);
        let k = live.switch_index("SW1").unwrap();
        // the LED's current over a short frame after a while (a reading is the mean since the one before)
        let led = |live: &mut Live| {
            run_for(live, 0.2);
            live.advance(0.02);
            live.current("D1").unwrap_or(0.0)
        };
        // the pull-up is on before the first read: no press counted at the start
        assert!(led(&mut live) < 1e-4, "dark until pressed");
        // the block it runs is lit up: the delay at the end of the loop while the button is up, the delay inside the
        // "while pressed" while it is held
        let (_, lines) = sim_core::sketch::blocks::from_code_with_lines(&text).unwrap();
        let block_now = |live: &Live| {
            let at = live.mcus[0].machine.as_ref().unwrap().line();
            at.and_then(|l| lines.iter().position(|&x| x == l))
        };
        assert_eq!(block_now(&live), Some(lines.len() - 1), "the loop's last delay");
        for n in 1..=2 {
            live.press(k);
            assert!(led(&mut live) > 2e-3, "lit while held");
            // setup 3, the if, its 4 blocks, the while: its delay is the 10th
            assert_eq!(block_now(&live), Some(9), "the delay in the while");
            live.release();
            assert!(led(&mut live) < 1e-4, "dark when let go");
            let serial = &live.mcus[0].machine.as_ref().unwrap().serial;
            assert!(serial.trim_end().ends_with(&format!("presses: {n}")), "{serial:?}");
        }
    }

    /// The Arduino pot sample: turning the knob up brightens the LED on D9, and the readings go to the serial monitor.
    #[test]
    fn the_arduino_reads_the_knob_and_sets_the_led() {
        let e = sample("arduino_pot.schjson");
        let mut live = with_sketch(&e);
        let k = live.knob_index("VR1").unwrap();
        let at = |live: &mut Live, pos: f64| {
            live.set_knob(k, pos);
            // the sketch reads the knob every 200 ms: the LED is read over a frame after it has
            run_for(live, 0.5);
            live.advance(0.05);
            live.current("D1").unwrap_or(0.0)
        };
        let (low, high) = (at(&mut live, 0.9), at(&mut live, 0.1));
        // the wiper nearer pin 1 (5 V) reads more
        assert!(high > low + 2e-3, "low {low} high {high}");
        let serial = &live.mcus[0].machine.as_ref().unwrap().serial;
        assert!(serial.lines().count() >= 4, "{serial}");
    }

    /// The board running the real chip with a program (W5 (b)): avr-sim's test firmware (tests/firmware/check.c: D13 turns over
    /// every 10 ms, D9 is a 25 % PWM of 1 kHz).
    fn with_real(e: &crate::schematic::SchEditor) -> Live {
        with_program(e, include_bytes!("../../../avr-sim/tests/firmware/check.elf"))
    }

    /// The board running the real chip with the program `elf`, the sensors on its I2C bus as the proto tab adds them.
    fn with_program(e: &crate::schematic::SchEditor, elf: &[u8]) -> Live {
        with_program_and(e, elf, &Default::default())
    }

    /// The same with EEPROMs that hold bytes already (by refdes).
    fn with_program_and(e: &crate::schematic::SchEditor, elf: &[u8], held: &BTreeMap<String, Vec<u8>>) -> Live {
        let l = sch_core::breadboard::auto_layout(&e.sch);
        let nets = sch_core::breadboard::board_nets(&e.sch, &l);
        let leds: Vec<String> = e.sch.components.iter().filter(|c| c.kind == sch_core::Kind::Led).map(|c| c.refdes.clone()).collect();
        let leds: Vec<String> = leds.into_iter().chain(e.sch.components.iter().flat_map(crate::breadboard::segments::leds).flatten()).collect();
        let knobs: Vec<String> = e.sch.components.iter().filter(|c| c.kind == sch_core::Kind::VSource).map(|c| c.refdes.clone()).collect();
        let mut live = Live::start(e.board_circuit(&nets, None).unwrap(), &leds, e.live_switches(), &knobs);
        crate::breadboard::power::add_sensors(&mut live, &e.sch, &nets, held);
        let image = avr_sim::read_elf(elf).unwrap();
        for refdes in crate::breadboard::sketch_ui::boards(&e.sch) {
            if let Some((vcc, gnd)) = crate::breadboard::sketch_ui::supply_nets(&e.sch, &refdes, &nets) {
                live.set_supply(&refdes, vcc, gnd);
            }
            let pins = crate::breadboard::sketch_ui::pin_nets(&e.sch, &refdes, &nets);
            live.add_real_mcu(refdes.clone(), crate::breadboard::sketch_ui::board_of(&e.sch, &refdes), pins);
            assert!(live.mcus.last().unwrap().waiting);
            live.give_program(&refdes, &image).unwrap();
        }
        live
    }

    /// The real chip's D13 lights the blink sample's LED on and off as its program says (every 10 ms here).
    #[test]
    fn the_real_chip_blinks_the_led() {
        let e = sample("arduino_blink.schjson");
        let mut live = with_real(&e);
        assert!(live.error.is_none(), "{:?}", live.error);
        let mut lit = vec![];
        for _ in 0..40 {
            run_for(&mut live, 0.005);
            lit.push(live.current("D1").unwrap_or(0.0) > 2e-3);
        }
        let changes = lit.windows(2).filter(|w| w[0] != w[1]).count();
        // 0.2 s: turned over 20 times by the program; read every 5 ms, so each change is seen
        assert!((17..=21).contains(&changes), "{changes} changes: {lit:?}");
        assert!(live.mcus[0].real.as_ref().unwrap().serial.starts_with("ee=42"));
    }

    /// The pot sample's LED on D9 with a sketch of the built-in reader writing `analogWrite(9, v)`: its current over a frame.
    fn led_with_analog_write(v: u8) -> f64 {
        let mut e = sample("arduino_pot.schjson");
        e.sketches.insert("U1".into(), format!("void setup() {{ pinMode(9, OUTPUT); analogWrite(9, {v}); }}
void loop() {{ delay(100); }}"));
        let mut live = with_sketch(&e);
        live.advance(0.02);
        live.advance(0.05);
        live.current("D1").unwrap_or(0.0)
    }

    /// `analogWrite` gives pulses, not their average voltage: a quarter of the time High lights the LED with a quarter of its
    /// current (the average voltage, 1.25 V, would be under the LED's forward voltage and leave it dark).
    #[test]
    fn analog_write_lights_an_led_for_its_share_of_the_time() {
        let (dim, bright) = (led_with_analog_write(64), led_with_analog_write(255));
        assert!(bright > 5e-3, "{bright}");
        assert!((dim / bright - 0.25).abs() < 0.03, "dim {dim} bright {bright}");
    }

    /// The real chip's timer PWM on D9 (25 % of 1 kHz) reaches the circuit as pulses: the LED has a quarter of its full current,
    /// and the pin's net reads a quarter of the supply on average.
    #[test]
    fn the_real_chips_pwm_dims_the_led() {
        let e = sample("arduino_pot.schjson");
        let mut live = with_real(&e);
        live.advance(0.02);
        live.advance(0.05);
        let dim = live.current("D1").unwrap_or(0.0);
        let bright = led_with_analog_write(255);
        assert!((dim / bright - 0.25).abs() < 0.03, "dim {dim} bright {bright}");
        let net = live.mcus[0].nets[9].clone().expect("D9 is wired");
        let v = live.voltage(&net).unwrap();
        assert!((v - 1.25).abs() < 0.1, "D9 {v} V");
    }

    /// The Mega sample: the Mega stays beside the breadboard with wires from only the pins it uses, and the sketch (A8, D22..D28,
    /// numbers of the Mega's own) runs a light along the four LEDs.
    #[test]
    fn the_mega_runs_a_light_along_its_leds() {
        let e = sample("arduino_mega.schjson");
        let l = sch_core::breadboard::auto_layout(&e.sch);
        let beside = l.off_board.iter().find(|o| o.refdes == "U1").expect("the Mega beside the board");
        // D22, D24, D26, D28, A8, 5V, GND: 7 of its 86 pins
        assert_eq!(beside.pins.len(), 7, "{:?}", beside.pins);
        assert!(!l.parts.iter().any(|p| p.refdes == "U1"));
        let mut live = with_sketch(&e);
        assert!(live.error.is_none(), "{:?}", live.error);
        assert!(live.mcus[0].machine.as_ref().is_some_and(|m| m.error.is_none()));
        let mut lit = std::collections::BTreeSet::new();
        for _ in 0..40 {
            live.advance(0.05);
            for d in ["D1", "D2", "D3", "D4"] {
                if live.current(d).unwrap_or(0.0) > 2e-3 {
                    lit.insert(d);
                }
            }
        }
        assert_eq!(lit.len(), 4, "every LED lit in turn: {lit:?}");
        let serial = &live.mcus[0].machine.as_ref().unwrap().serial;
        assert!(serial.lines().count() >= 1, "{serial}");
    }

    /// The Uno sample: the Uno stays beside the breadboard like the Mega, and the sketch fades the LEDs on D3, D5, D6 in turn.
    #[test]
    fn the_uno_fades_its_leds_in_turn() {
        let e = sample("arduino_uno.schjson");
        let l = sch_core::breadboard::auto_layout(&e.sch);
        let beside = l.off_board.iter().find(|o| o.refdes == "U1").expect("the Uno beside the board");
        // D3, D5, D6, A0, 5V, GND: 6 of its 32 pins
        assert_eq!(beside.pins.len(), 6, "{:?}", beside.pins);
        let mut live = with_sketch(&e);
        assert!(live.error.is_none(), "{:?}", live.error);
        assert_eq!(live.mcus[0].board, sim_core::sketch::Board::Uno);
        let mut lit = std::collections::BTreeSet::new();
        for _ in 0..60 {
            live.advance(0.05);
            for d in ["D1", "D2", "D3"] {
                if live.current(d).unwrap_or(0.0) > 2e-3 {
                    lit.insert(d);
                }
            }
        }
        assert_eq!(lit.len(), 3, "every LED lit in turn: {lit:?}");
    }

    /// The SHT31 sample (W5 ⑤): avr-sim's test firmware reading the sensor over I2C (tests/firmware/sht3x.ino: "t=… rh=…" every
    /// 200 ms) hears the room's temperature and the humidity knob; with SDA off the chip's pin it hears nothing.
    #[test]
    fn the_real_chip_reads_the_sht31_on_its_bus() {
        let sht = include_bytes!("../../../avr-sim/tests/firmware/sht3x.elf");
        let e = sample("arduino_sht31.schjson");
        assert!(e.sketch_real.contains("U1"), "the sample runs the real chip");
        let mut live = with_program(&e, sht);
        assert_eq!(live.sensors.len(), 1);
        assert_eq!(live.sensors[0].on, [("U1".to_string(), 0x44)]);
        run_for(&mut live, 0.5);
        let serial = |live: &Live| live.mcus[0].real.as_ref().unwrap().serial.clone();
        assert!(serial(&live).contains("status=10\r\nt=25.0 rh=50.0\r\n"), "{:?}", serial(&live));
        live.humidity = 72.5;
        run_for(&mut live, 0.5);
        assert!(serial(&live).trim_end().ends_with("t=25.0 rh=72.5"), "{:?}", serial(&live));

        // SDA wired elsewhere: the sensor is not on the chip's bus
        let mut e = sample("arduino_sht31.schjson");
        for l in e.sch.labels.iter_mut().filter(|l| l.text == "SDA") {
            if l.pos.0 < 0 {
                l.text = "SDA2".into();
            }
        }
        let mut live = with_program(&e, sht);
        assert!(live.sensors[0].on.is_empty());
        run_for(&mut live, 0.3);
        assert!(serial(&live).contains("no sensor") && !serial(&live).contains("t="), "{:?}", serial(&live));
    }

    /// The bare ATmega328P with a 24LC256: its program counts how often it was started in the EEPROM, and the LED blinks that many
    /// times. What the EEPROM holds goes into the next run.
    #[test]
    fn the_atmega328p_counts_its_starts_in_the_eeprom() {
        let elf = include_bytes!("../../../avr-sim/tests/firmware/boot_count.elf");
        let e = sample("eeprom_boot_count.schjson");
        let mut held: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for start in 1..=3 {
            // what the run before left in the EEPROM goes in (`power.rs` hands it over the same way)
            let mut live = with_program_and(&e, elf, &held);
            assert_eq!(live.mcus[0].board, sim_core::sketch::Board::Mega328);
            assert_eq!(live.sensors[0].on, [("U1".to_string(), 0x50)]);
            let (mut blinks, mut lit) = (0, false);
            for _ in 0..150 {
                live.advance(0.02);
                let now = live.current("D1").unwrap_or(0.0) > 2e-3;
                blinks += usize::from(now && !lit);
                lit = now;
            }
            let serial = live.mcus[0].real.as_ref().unwrap().serial.clone();
            assert!(serial.contains(&format!("start {start}\r\n")), "{serial:?}");
            assert_eq!(blinks, start, "the LED");
            held.insert("U2".into(), live.sensors[0].bytes.clone());
        }
    }

    /// The port expander sample: the sketch counts in binary on GPA0..GPA3, whose LEDs light by the pins the MCP23017 drives; the button on
    /// GPB0, pulled up inside, turns the count round while it is held.
    #[test]
    fn the_mcp23017_drives_its_leds_and_reads_its_button() {
        let e = sample("io_expander_mcp23017.schjson");
        let mut live = with_program(&e, include_bytes!("../../../avr-sim/tests/firmware/io_expander.elf"));
        assert_eq!(live.sensors[0].on, [("U1".to_string(), 0x20)]);
        let shown = |live: &Live| (1..=4).map(|k| u32::from(live.current(&format!("D{k}")).unwrap_or(0.0) > 2e-3) << (k - 1)).sum::<u32>();
        let (mut seen, mut last) = (vec![], 99);
        for k in 0..100 {
            if k == 60 {
                live.press(0);
            }
            live.advance(0.02);
            let now = shown(&live);
            // (twice the same: not in the middle of a change)
            if now == last && seen.last() != Some(&now) {
                seen.push(now);
            }
            last = now;
        }
        // 1.2 s up, then 0.8 s down
        let top = seen.iter().position(|n| n == seen.iter().max().unwrap()).unwrap();
        assert!(seen[..=top].windows(2).all(|w| w[1] == w[0] + 1) && seen[top..].windows(2).all(|w| w[1] + 1 == w[0]), "{seen:?}");
        assert!(top >= 4 && seen.len() - top >= 3, "{seen:?}");
        // an LED has the port's 100 ohm in series with its 330
        let i = (1..=4).filter_map(|k| live.current(&format!("D{k}"))).fold(0.0, f64::max);
        assert!((4e-3..9e-3).contains(&i), "{i}");
    }

    /// The clock sample: a new DS1307 is set once and counts on; what it held goes into the next run, which does not set it again.
    #[test]
    fn the_ds1307_goes_on_from_where_it_was() {
        let elf = include_bytes!("../../../avr-sim/tests/firmware/clock.elf");
        let e = sample("clock_ds1307.schjson");
        let mut live = with_program(&e, elf);
        assert_eq!(live.sensors[0].on, [("U1".to_string(), 0x68)]);
        run_for(&mut live, 3.3);
        assert_eq!(live.mcus[0].real.as_ref().unwrap().serial.lines().map(str::trim).collect::<Vec<_>>(), ["12:59:57", "12:59:58", "12:59:59", "13:00:00"]);
        let held = [("U2".to_string(), live.sensors[0].bytes.clone())].into_iter().collect();
        let mut live = with_program_and(&e, elf, &held);
        run_for(&mut live, 1.3);
        assert_eq!(live.mcus[0].real.as_ref().unwrap().serial.lines().map(str::trim).collect::<Vec<_>>(), ["13:00:00", "13:00:01"]);
    }

    /// The DAC and the ADC on one bus (avr-sim's chips.ino): the MCP4725's output is a voltage in the circuit, and the ADS1115 measures
    /// the circuit's.
    #[test]
    fn the_mcp4725_and_the_ads1115_meet_in_the_circuit() {
        let mut e = sample("clock_ds1307.schjson");
        let part = |n: &str| {
            let p = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|p| p.name == n).unwrap();
            (p.symbol(), p.default_value(), p.footprint_name(), p)
        };
        for (n, x, pins) in [
            ("MCP4725A0T-E/CH", 200, &[("VDD", "5V"), ("VSS", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("A0", "GND"), ("VOUT", "OUTA")][..]),
            ("ADS1115IDGSR", 260, &[("VDD", "5V"), ("GND", "GND"), ("SCL", "SCL"), ("SDA", "SDA"), ("ADDR", "GND"), ("AIN0", "OUTA"), ("AIN1", "GND"), ("AIN2", "GND"), ("AIN3", "GND"), ("ALERT/RDY", "ALERT")][..]),
        ] {
            let (sym, value, fp, def) = part(n);
            let u = e.sch.add_custom(sym, &value, &fp, (x, 0), 0);
            for (name, net) in pins {
                let number = &def.pins.iter().find(|p| p.name == *name).unwrap().number;
                let (_, at) = e.sch.components[u].pins().into_iter().find(|(p, _)| p == number).unwrap();
                e.sch.labels.push(sch_core::Label { pos: at, text: net.to_string() });
            }
        }
        let mut live = with_program(&e, include_bytes!("../../../avr-sim/tests/firmware/chips.elf"));
        assert!(live.error.is_none(), "{:?}", live.error);
        run_for(&mut live, 0.2);
        // (the voltage told is the mean of the last call's time: one long call would hold the start as well)
        run_for(&mut live, 0.01);
        // the sketch leaves the DAC at three quarters of 5 V; the ADC's last reading, AIN0 - AIN1 at 2.048 V, is over its range
        let v = live.voltage("OUTA").unwrap();
        assert!((v - 3.75).abs() < 0.02, "{v}");
        let text = live.mcus[0].real.as_ref().unwrap().serial.clone();
        assert!(text.contains("diff 7F FF") && text.contains("ain1 0 0"), "{text}");
    }

    fn lines(live: &Live) -> Vec<String> {
        live.mcus[0].real.as_ref().unwrap().serial.lines().map(|l| l.trim().to_string()).collect()
    }

    /// The weather sample: both sensors run on the Nano's 3.3 V and answer; the sketch's own formulas give back the room and the light.
    #[test]
    fn the_weather_sample_tells_the_room() {
        let mut live = with_program(&sample("weather_bme280.schjson"), include_bytes!("../../../avr-sim/tests/firmware/weather.elf"));
        assert!(live.error.is_none(), "{:?}", live.error);
        let on: Vec<u8> = live.sensors.iter().flat_map(|s| s.on.iter().map(|o| o.1)).collect();
        assert_eq!(on, [0x76, 0x23]);
        (live.room_c, live.humidity) = (27.0, 62.0);
        run_for(&mut live, 0.4);
        assert_eq!(lines(&live)[0], "27.0 C  62.0 %  1013.2 hPa  300 lx");
    }

    /// The power meter sample: 12 V through 0.1 ohm into 220 ohm.
    #[test]
    fn the_ina219_sample_measures_its_load() {
        let mut live = with_program(&sample("power_meter_ina219.schjson"), include_bytes!("../../../avr-sim/tests/firmware/power_meter.elf"));
        assert_eq!(live.sensors[0].on, [("U1".to_string(), 0x40)]);
        run_for(&mut live, 0.6);
        let l = lines(&live);
        let n: Vec<f64> = l.last().unwrap().split_whitespace().filter_map(|w| w.parse().ok()).collect();
        assert!((n[0] - 11.99).abs() < 0.015 && (n[1] - 54.5).abs() < 0.2 && (n[2] - 0.65).abs() < 0.01, "{l:?}");
    }

    /// The servo board sample: the PCA9685 is told over I2C, and its pulses turn the servos and dim the LED.
    #[test]
    fn the_pca9685_turns_its_servos() {
        let mut live = with_program(&sample("servo_board_pca9685.schjson"), include_bytes!("../../../avr-sim/tests/firmware/servo_board.elf"));
        assert!(live.error.is_none(), "{:?}", live.error);
        assert_eq!((live.sensors[0].on.len(), live.servos.len()), (1, 2));
        run_for(&mut live, 0.6);
        let at = |live: &Live| (live.servos[0].angle, live.servos[1].angle);
        let (a, b) = at(&live);
        assert!((a - 30.0).abs() < 1.5 && (b - 150.0).abs() < 1.5, "{a} {b}");
        run_for(&mut live, 0.9);
        let (a, b) = at(&live);
        assert!((a - 150.0).abs() < 1.5 && (b - 30.0).abs() < 1.5, "{a} {b}");
    }

    /// The thermometer sample: the DS18B20 tells the room's temperature and the MAX7219 lights the digits; the light of a segment is its
    /// share of the scan.
    #[test]
    fn the_thermometer_shows_the_room() {
        let mut live = with_program(&sample("thermometer_max7219.schjson"), include_bytes!("../../../avr-sim/tests/firmware/thermometer.elf"));
        assert!(live.error.is_none(), "{:?}", live.error);
        assert!(live.parts.iter().all(|p| p.on.is_some()), "{:?}", live.parts.iter().map(|p| (&p.refdes, &p.on)).collect::<Vec<_>>());
        live.room_c = 23.5;
        run_for(&mut live, 0.9);
        assert_eq!(lines(&live), ["23.5"]);
        // from the left: dark, 2, 3., 5
        let on = |live: &Live, seg: &str| live.current(&format!("DS1.D{seg}")).unwrap_or(-1.0);
        let shown: Vec<String> = (1..=4).map(|d| ["a", "b", "c", "d", "e", "f", "g", "dp"].iter().filter(|s| on(&live, &format!("{s}{d}")) > 0.4e-3).copied().collect()).collect();
        assert_eq!(shown, ["", "abdeg", "abcdgdp", "acdfg"], "{:?}", live.current("DS1.Da2"));
        // 20 mA a segment (30 kohm) for 17/32 of a quarter of the time
        let i = on(&live, "a2");
        assert!((1.8e-3..3.4e-3).contains(&i), "{i}");
    }

    /// The distance light: 80 cm away two green LEDs, 10 cm four red ones; the chain hears its first DIN through 330 ohm.
    #[test]
    fn the_ws2812b_follow_the_distance() {
        let mut live = with_program(&sample("distance_ws2812b.schjson"), include_bytes!("../../../avr-sim/tests/firmware/distance_light.elf"));
        assert!(live.parts.iter().all(|p| p.on.is_some()), "{:?}", live.parts.iter().map(|p| (&p.refdes, &p.on)).collect::<Vec<_>>());
        let colours = |live: &Live| live.parts.iter().filter(|p| p.kind == avr_sim::PinPart::Ws2812b).map(|p| p.colour).collect::<Vec<_>>();
        run_for(&mut live, 0.2);
        assert_eq!(colours(&live), [[0, 60, 0], [0, 60, 0], [0, 0, 0], [0, 0, 0]], "{:?}", lines(&live));
        let k = live.knob_index("V1").unwrap();
        live.set_knob(k, 0.1);
        run_for(&mut live, 0.4);
        assert_eq!(colours(&live), [[80, 0, 0]; 4], "{:?}", lines(&live));
    }

    /// The scale: the bridge's 0 is taken at the start, then what is put on it is told.
    #[test]
    fn the_hx711_weighs_its_load() {
        let e = sample("scale_hx711.schjson");
        let mut live = with_program(&e, include_bytes!("../../../avr-sim/tests/firmware/scale.elf"));
        let k = live.knob_index("V1").unwrap();
        live.set_knob(k, 0.0);
        run_for(&mut live, 0.55);
        live.set_knob(k, 1.0);
        run_for(&mut live, 1.0);
        let l = lines(&live);
        assert_eq!(l[..2], ["ready", "0.0 g"]);
        let g: f64 = l.last().unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!((g - 1000.0).abs() < 5.0, "{l:?}");
    }

    /// The MCP3008, the 25LC256 and the DHT22 together: what the EEPROM was given is there after the supply was cut.
    #[test]
    fn the_spi_logger_goes_on_where_it_was() {
        let elf = include_bytes!("../../../avr-sim/tests/firmware/spi_logger.elf");
        let e = sample("spi_logger_mcp3008.schjson");
        let mut live = with_program(&e, elf);
        (live.room_c, live.humidity) = (-3.0, 41.5);
        run_for(&mut live, 1.4);
        let l = lines(&live);
        assert_eq!(l[0], "0 records");
        assert!(l[1].ends_with(" V  -3.0 C  41.5 %"), "{l:?}");
        let mem = live.parts.iter().find(|p| p.kind == avr_sim::PinPart::Eeprom25lc256).unwrap();
        assert_eq!(mem.bytes[0], 1);
        let held = [(mem.refdes.clone(), mem.bytes.clone())].into_iter().collect();
        let mut live = with_program_and(&e, elf, &held);
        run_for(&mut live, 0.1);
        assert_eq!(lines(&live), ["1 records"]);
    }

    /// The MCP4921's voltages come back through the MCP3208 on the same wires, within a step or two; then the triangle runs.
    #[test]
    fn the_dac_is_read_back_by_the_adc() {
        let mut live = with_program(&sample("dac_adc_mcp4921.schjson"), include_bytes!("../../../avr-sim/tests/firmware/dac_adc.elf"));
        run_for(&mut live, 0.15);
        let l = lines(&live);
        for (k, line) in l[..5].iter().enumerate() {
            let (sent, read) = line.split_once(" -> ").unwrap();
            assert_eq!(sent, format!("{}", k * 1000));
            assert!((read.parse::<f64>().unwrap() - 1000.0 * k as f64).abs() <= 3.0, "{l:?}");
        }
        let (mut lo, mut hi) = (5.0f64, 0.0f64);
        for _ in 0..40 {
            live.advance(0.01);
            let v = live.voltage("OUT").unwrap();
            (lo, hi) = (lo.min(v), hi.max(v));
        }
        assert!(lo < 0.4 && hi > 4.6, "{lo} {hi}");
    }

    /// The thermometer with a bar of LEDs: one at 20 deg C, one more for every two degrees, over the two wires of I2C.
    #[test]
    fn the_thermo_bar_follows_the_room() {
        let mut live = with_program(&sample("thermo_bar_mcp9808.schjson"), include_bytes!("../../../avr-sim/tests/firmware/thermo_bar.elf"));
        assert!(live.error.is_none(), "{:?}", live.error);
        let shown = |live: &Live| (1..=8).filter(|k| live.current(&format!("D{k}")).unwrap_or(0.0) > 1e-3).count();
        run_for(&mut live, 0.4);
        assert_eq!((lines(&live)[0].as_str(), shown(&live)), ("25.00 C 3", 3));
        live.room_c = 31.3;
        run_for(&mut live, 0.6);
        assert_eq!(shown(&live), 6, "{:?}", lines(&live));
    }

    /// The third batch's parts in one circuit (avr-sim's third_parts.ino): what they measure comes from the circuit, and what they do goes
    /// back into it. The BMP280 and the VEML7700 on the Nano's 3.3 V.
    #[test]
    fn the_third_batch_meets_the_circuit() {
        let mut e = sample("clock_ds1307.schjson");
        let def = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|p| p.name == n).unwrap();
        let nano = def("ARDUINO_NANO");
        let of = |d: &part_lib::PartDef, name: &str| d.pins.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{} {name}", d.name)).number.clone();
        let own = [("D9", "CSP"), ("D10", "CSA"), ("D11", "MOSI"), ("D12", "MISO"), ("D13", "SCK"), ("3V3", "3V3")];
        let bus = [("SCL", "SCL"), ("SDA", "SDA")];
        let parts: [(&str, &[(&str, &str)]); 8] = [
            ("ADS1015IDGSR", &[("VDD", "5V"), ("GND", "GND"), ("ADDR", "GND"), ("AIN0", "X"), ("AIN1", "GND"), ("AIN2", "GND"), ("AIN3", "GND")]),
            ("TMP117AIDRVR", &[("V+", "5V"), ("GND", "GND"), ("ADD0", "5V")]),
            ("MCP9808T-E/MS", &[("VDD", "5V"), ("GND", "GND"), ("A0", "GND"), ("A1", "GND"), ("A2", "GND"), ("ALERT", "HOT")]),
            ("MCP23008-E/P", &[("VDD", "5V"), ("VSS", "GND"), ("A0", "GND"), ("A1", "GND"), ("A2", "GND"), ("RESET", "5V"), ("GP0", "P0"), ("GP1", "P1"), ("GP4", "5V"), ("GP7", "P7")]),
            ("BMP280", &[("VDD", "3V3"), ("VDDIO", "3V3"), ("CSB", "3V3"), ("SDO", "GND"), ("GND", "GND")]),
            ("VEML7700-TR", &[("VDD", "3V3"), ("GND", "GND"), ("LUX", "LUX")]),
            ("MCP3202-CI/P", &[("VDD/VREF", "5V"), ("VSS", "GND"), ("CS/SHDN", "CSA"), ("CLK", "SCK"), ("DIN", "MOSI"), ("DOUT", "MISO"), ("CH0", "X"), ("CH1", "GND")]),
            ("MCP4131-103E/P", &[("VDD", "5V"), ("VSS", "GND"), ("CS", "CSP"), ("SCK", "SCK"), ("SDI/SDO", "MOSI"), ("P0A", "5V"), ("P0W", "WIPER"), ("P0B", "GND")]),
        ];
        let label = |s: &mut sch_core::Schematic, u: usize, n: &str, net: &str| {
            let (_, at) = s.components[u].pins().into_iter().find(|(p, _)| p == n).unwrap();
            s.labels.push(sch_core::Label { pos: at, text: net.into() });
        };
        let u1 = e.sch.components.iter().position(|c| c.refdes == "U1").unwrap();
        for (pin, net) in own {
            label(&mut e.sch, u1, &of(&nano, pin), net);
        }
        for (k, (name, pins)) in parts.iter().enumerate() {
            let d = def(name);
            let u = e.sch.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (200 + 60 * k as i32, 0), 0);
            for (pin, net) in pins.iter().chain(if k < 6 { &bus[..] } else { &[] }) {
                label(&mut e.sch, u, &of(&d, pin), net);
            }
        }
        for (k, (kind, value, a, b)) in [(sch_core::Kind::VSource, "1.25", "X", "GND"), (sch_core::Kind::VSource, "1", "LUX", "GND"), (sch_core::Kind::Resistor, "10k", "5V", "HOT")].into_iter().enumerate() {
            let u = e.sch.add(kind, (200 + 60 * k as i32, 100), 0);
            e.sch.components[u].value = value.into();
            let pins: Vec<String> = e.sch.components[u].pins().into_iter().map(|p| p.0).collect();
            label(&mut e.sch, u, &pins[0], a);
            label(&mut e.sch, u, &pins[1], b);
        }
        let mut live = with_program(&e, include_bytes!("../../../avr-sim/tests/firmware/third_parts.elf"));
        assert!(live.error.is_none(), "{:?}", live.error);
        let on: Vec<u8> = live.sensors.iter().flat_map(|s| s.on.iter().map(|o| o.1)).collect();
        assert_eq!(on, [0x68, 0x48, 0x49, 0x18, 0x20, 0x76, 0x10]);
        // the wiper: the middle, then where each command put it
        let mut wiper: Vec<i32> = vec![];
        for _ in 0..80 {
            live.advance(0.02);
            let tap = (live.voltage("WIPER").unwrap() / 5.0 * 128.0).round() as i32;
            if wiper.last() != Some(&tap) {
                wiper.push(tap);
            }
        }
        for tap in [32, 33, 31, 128, 0] {
            assert!(wiper.contains(&tap), "{tap}: {wiper:?}");
        }
        let l = lines(&live);
        for want in ["ads 0 1 625 0", "nine 84 1024 49552 3", "port 21 5 240 128", "light 0 14880 465 50305", "bmp 88 2500 10132 0", "end"] {
            assert!(l.iter().any(|x| x == want), "{want}: {l:?}");
        }
        assert!(l[0].starts_with("adc2 10") && l[0].ends_with(" 0"), "{l:?}");
        let v = |n: &str| live.voltage(n).unwrap();
        assert!(v("P0") > 4.9 && v("P1") < 0.1 && v("P7") > 4.9 && v("HOT") < 0.1, "{} {} {} {}", v("P0"), v("P1"), v("P7"), v("HOT"));
    }

    /// The parts are found by their models' names, and have the pins that are asked for.
    #[test]
    fn the_new_parts_have_the_pins_asked_for() {
        use avr_sim::Chip;
        let i2c = [
            (Chip::Tmp102, "TMP102AIDRLR"),
            (Chip::Mcp3421, "MCP3421A0T-E/CH"),
            (Chip::Ads1015, "ADS1015IDGSR"),
            (Chip::Tmp117, "TMP117AIDRVR"),
            (Chip::Mcp9808, "MCP9808T-E/MS"),
            (Chip::Mcp23008, "MCP23008-E/P"),
            (Chip::Bmp280, "BMP280"),
            (Chip::Veml7700, "VEML7700-TR"),
        ];
        for (kind, name) in i2c {
            let p = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|p| p.name == name).unwrap();
            assert_eq!(I2cKind::of(&p.sim.as_ref().unwrap().name), Some(I2cKind::Chip(kind)));
            // every pin asked for is there
            for pin in I2cKind::Chip(kind).pins() {
                assert!(p.pins.iter().any(|q| q.name == *pin), "{name} {pin}");
            }
        }
        for name in ["MCP3204-CI/P", "MCP3208-CI/P", "MCP4921-E/P", "MCP4922-E/P", "MCP3202-CI/P", "MCP4131-103E/P"] {
            let p = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|p| p.name == name).unwrap();
            let kind = super::super::pin_parts::kind_of(&p.sim.as_ref().unwrap().name).unwrap();
            let missing: Vec<_> = super::super::pin_parts::pins(kind).iter().filter(|pin| !p.pins.iter().any(|q| q.name == **pin)).collect();
            let want: &[&str] = match name {
                "MCP3204-CI/P" => &["CH4", "CH5", "CH6", "CH7"],
                "MCP4921-E/P" => &["VREFB", "SHDN"],
                _ => &[],
            };
            assert_eq!(missing.iter().map(|s| **s).collect::<Vec<_>>(), want, "{name}");
        }
    }

    /// The stepping motor sample in circuitCad's reading: the ULN2003A pulls the four windings down one after the other, never more than two
    /// at a time, about 80 mA each (5 V less the driver's 0.9 V over 50 ohm).
    #[test]
    fn the_stepping_motors_windings_take_their_turns() {
        let e = sample("stepper_28byj48.schjson");
        let mut live = with_sketch(&e);
        assert!(live.error.is_none(), "{:?}", live.error);
        assert!(live.mcus[0].machine.as_ref().is_some_and(|m| m.error.is_none()), "{:?}", live.mcus[0].machine.as_ref().and_then(|m| m.error.clone()));
        let mut seen: Vec<u32> = vec![];
        for _ in 0..240 {
            live.advance(0.005);
            let on = ["BLUE", "PINK", "YELLOW", "ORANGE"].iter().enumerate().map(|(k, n)| u32::from(live.voltage(n).unwrap() < 2.0) << k).sum();
            if seen.last() != Some(&on) {
                seen.push(on);
            }
        }
        let table = [1, 3, 2, 6, 4, 12, 8, 9];
        let full: Vec<u32> = seen.into_iter().filter(|n| *n != 0).collect();
        assert!(full.len() >= 12, "{full:?}");
        for w in full.windows(2) {
            let k = table.iter().position(|t| *t == w[0]).unwrap_or_else(|| panic!("{full:?}"));
            assert_eq!(w[1], table[(k + 1) % 8], "{full:?}");
        }
    }

    /// The ATtiny85 sample (W5 ③) in circuitCad's reading: the LED on PB1 blinks at the knob's pace; with its bench supply at 0 V
    /// the chip stands still (no LED), and with it back it goes on blinking.
    #[test]
    fn the_attiny85_blinks_on_its_own_supply_only() {
        let e = sample("attiny85_blink.schjson");
        let mut live = with_sketch(&e);
        assert!(live.error.is_none(), "{:?}", live.error);
        assert_eq!(live.mcus[0].board, sim_core::sketch::Board::Tiny85);
        assert!(live.mcus[0].machine.as_ref().is_some_and(|m| m.error.is_none()));
        let lit = |live: &mut Live, s: f64| {
            let mut seen = vec![];
            for _ in 0..(s / 0.02) as usize {
                live.advance(0.02);
                seen.push(live.current("D1").unwrap_or(0.0) > 2e-3);
            }
            (seen.iter().filter(|x| **x).count(), seen.len())
        };
        let (on, n) = lit(&mut live, 2.0);
        assert!(on > n / 5 && on < n * 4 / 5, "blinking: lit {on} of {n}");
        let v1 = live.knob_index("V1").unwrap();
        live.set_knob(v1, 0.0);
        assert_eq!(lit(&mut live, 1.0).0, 0, "no supply, no light");
        live.set_knob(v1, 5.0);
        let (on, n) = lit(&mut live, 2.0);
        assert!(on > n / 5 && on < n * 4 / 5, "blinking again: lit {on} of {n}");
    }

    /// The real ATtiny85 (avr-sim's tests/firmware/tiny85.ino: PB1 turns over every 10 ms, A1 is read and sent on the Serial in
    /// software on PB0) on the sample's board: the knob's voltage comes back on the serial monitor.
    #[test]
    fn the_real_attiny85_sends_its_serial_in_software() {
        let e = sample("attiny85_blink.schjson");
        let mut live = with_program(&e, include_bytes!("../../../avr-sim/tests/firmware/tiny85.elf"));
        while live.time() < 0.35 {
            live.advance(0.05);
        }
        let knob = live.voltage("KNOB").unwrap();
        let chip = live.mcus[0].real.as_ref().unwrap();
        assert!(chip.avr.stopped().is_none());
        let first = chip.serial.lines().next().unwrap_or("");
        let a1: f64 = first.strip_prefix("a1=").and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(-1.0);
        assert!((a1 - knob / 5.0 * 1023.0).abs() < 3.0, "{:?} with A1 at {knob} V", chip.serial);
    }

    /// The angle of a servo's pulse: Arduino's 544 us is 0 degrees, 2400 us 180, between them in proportion; no servo signal at
    /// 490 Hz (analogWrite) or with no pulse.
    #[test]
    fn a_pulse_gives_the_servo_its_angle() {
        let near = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 0.5);
        assert!(near(servo_angle(544e-6, 50.0), 0.0));
        assert!(near(servo_angle(1472e-6, 50.0), 90.0));
        assert!(near(servo_angle(2400e-6, 50.0), 180.0));
        assert!(near(servo_angle(2600e-6, 50.0), 180.0));
        assert_eq!(servo_angle(1e-3, 490.0), None);
        assert_eq!(servo_angle(0.0, 50.0), None);
    }

    /// The servo sample (W5 ⑤) with avr-sim's servo firmware (tests/firmware/servo.ino: 0, 90, 180 degrees, 300 ms each, on D9):
    /// the shaft turns from the middle to each, at the servo's pace.
    #[test]
    fn the_servo_turns_to_the_pulses_angle() {
        let e = sample("arduino_servo.schjson");
        assert!(e.sketch_real.contains("U1"));
        let mut live = with_program(&e, include_bytes!("../../../avr-sim/tests/firmware/servo.elf"));
        assert_eq!(live.servos.len(), 1);
        let angle = |live: &Live| live.servos[0].angle;
        // from 90 to 0 at 600 degrees a second: half way after about 0.1 s (the first pulse comes about 20 ms in)
        run_for(&mut live, 0.1);
        assert!(angle(&live) < 80.0 && angle(&live) > 10.0, "{}", angle(&live));
        run_for(&mut live, 0.18);
        assert!(angle(&live) < 2.0, "{}", angle(&live));
        assert!(live.servos[0].powered);
        run_for(&mut live, 0.3);
        assert!((angle(&live) - 90.0).abs() < 2.0, "{}", angle(&live));
        run_for(&mut live, 0.3);
        assert!(angle(&live) > 178.0, "{}", angle(&live));
    }
}
