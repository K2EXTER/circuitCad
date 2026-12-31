//! The real instructions of an AVR microcontroller (candidate W5 (b)): the program built by avr-gcc (arduino-cli for a sketch) runs
//! in simavr (bundled in simavr/, GPL-3.0, copied by tools/vendor_simavr.py), cycle by cycle, with its timers, UART, ADC and
//! EEPROM. The circuit is solved beside it: [`Board::advance`] runs the chip to a time with the pins' voltages of the circuit as its
//! inputs, and gives what each pin does for the circuit (an output's average level over the step: PWM and `tone` too).
//!
//! The ELF is read here ([`read_elf`]): the flash from the loadable segments, the EEPROM from the `.eeprom` one.

use std::ffi::{c_char, CString};

/// The parts that are registers on the I2C bus (c/i2c_chips.c), with what `Avr::set_chip` gives them and `Avr::chip_out` tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Chip {
    /// A 12-bit DAC with an EEPROM. In: nothing. Out: the output as a share of VDD, the power-down bits (0 on; 1, 2, 3: 1, 100, 500 kohm to
    /// ground).
    Mcp4725 = 0,
    /// A 16-bit ADC. In: AIN0..AIN3 and VDD (volts from GND). Out: 1 while ALERT/RDY is pulled low.
    Ads1115 = 1,
    /// Sixteen port pins. In: GPA0..GPA7, GPB0..GPB7 and RESET as 0 or 1. Out: for each port pin 0 an input, 1 an input pulled up, 2 low,
    /// 3 high; then INTA and INTB: 0 low, 1 high, 2 let go.
    Mcp23017 = 2,
    /// Clocks. In: nothing, the DS3231 the temperature (deg C). Out: SQW let go (1) or low (0); its frequency while it is a square wave faster
    /// than 1 Hz, else 0; the DS3231's 32 kHz output on.
    Ds1307 = 3,
    Ds3231 = 4,
    /// Current and power monitors. In: the volts from IN+ to IN-, the volts of the bus. Out (INA226): 1 while ALERT is pulled low.
    Ina219 = 5,
    Ina226 = 6,
    /// A temperature sensor with a thermostat. In: deg C. Out: 1 while O.S. is pulled low.
    Lm75 = 7,
    /// An ambient light sensor. In: lux.
    Bh1750 = 8,
    /// Temperature, humidity and pressure. In: deg C, %RH, Pa.
    Bme280 = 9,
    /// Sixteen PWM outputs. Out: the share of the time each is high, their frequency (Hz), and 1 while they drive high as well (else open
    /// drain).
    Pca9685 = 10,
    /// A temperature sensor of twelve bits for a 3.3 V bus, with a thermostat. In: deg C. Out: 1 while ALERT is pulled low.
    Tmp102 = 11,
    /// An 18-bit ADC with a reference and a gain of its own. In: the volts from VIN+ to VIN-.
    Mcp3421 = 12,
    /// The ADS1115 in twelve bits, and quicker. In and out as its.
    Ads1015 = 13,
    /// Precise temperature sensors with alerts. In: deg C. Out: 1 while ALERT is pulled low.
    Tmp117 = 14,
    Mcp9808 = 15,
    /// Eight port pins: the first port of the MCP23017. In and out as its (GPB nothing, INT where INTA is).
    Mcp23008 = 16,
    /// Temperature and pressure. In as the BME280's.
    Bmp280 = 17,
    /// An ambient light sensor. In: lux.
    Veml7700 = 18,
}

/// How many values `Avr::chip_out` tells.
pub const CHIP_OUT: usize = 18;

#[repr(C)]
struct CcAvr {
    _p: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CcEvent {
    cycle: u64,
    port: u8,
    bit: u8,
    value: u8,
    timer: u8,
}

/// The parts on the chip's own pins (c/pin_parts.c): SPI, one wire, and timing of their own. The wires in the order of `Avr::add_part`, what
/// `Avr::set_part` gives, what `Avr::part_out` tells and what `Avr::part_mem` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PinPart {
    /// A 10-bit ADC. Wires: CS, CLK, DIN, DOUT. In: CH0..CH7 and VREF (volts from its ground).
    Mcp3008 = 0,
    /// A display driver. Wires: LOAD, CLK, DIN; `num`: the number + 1 of the one before it in a chain (0: none). Out: the segments of each
    /// digit (bit 6 a … bit 0 g, bit 7 the point), how many digits are scanned (0: shut down), the share of a digit's time it is lit.
    Max7219 = 1,
    /// An EEPROM of 32 KB. Wires: CS, SCK, SI, SO. Memory: its bytes.
    Eeprom25lc256 = 2,
    /// A RAM of 128 KB. Wires as the EEPROM's.
    Sram23lc1024 = 3,
    /// A thermometer. Wire: DQ. In: deg C, 1 when it has a supply of its own. `num`: its serial number. Memory: TH, TL, configuration.
    Ds18b20 = 4,
    /// A thermometer and hygrometer. Wire: DATA. In: deg C, %RH.
    Dht22 = 5,
    /// A chain of `num` colour LEDs. Wire: DIN of the first. Memory: green, red and blue of each, as shown.
    Ws2812b = 6,
    /// A distance meter. Wires: TRIG, ECHO. In: metres. Out: ECHO.
    HcSr04 = 7,
    /// A load cell's ADC. Wires: PD_SCK, DOUT. In: INA+, INA-, INB+, INB-, AVDD (volts), RATE (0 or 1).
    Hx711 = 8,
    /// ADCs of twelve bits, of eight channels and of four. Wires and in as the MCP3008's.
    Mcp3208 = 9,
    Mcp3204 = 10,
    /// Two DACs of twelve bits (the MCP4921 has the first only). Wires: CS, SCK, SDI, LDAC (none: not on the chip). In: VREFA and VREFB (volts),
    /// LDAC and SHDN as 0 or 1. Out: for each its output as a share of its reference (0 to 2), and 1 while it is on.
    Mcp4922 = 11,
    /// An ADC of twelve bits and two channels, its supply the reference. Wires: CS, CLK, DIN, DOUT. In: CH0, CH1 and VDD (volts).
    Mcp3202 = 12,
    /// A potentiometer of 129 taps (written only: its answers on the shared pin are not given). Wires: CS, SCK, SDI. Out: the tap (0 the B end,
    /// 128 the A end), and the control register: bit 0 the B end connected, 1 the wiper, 2 the A end, 3 (0) shut down.
    Mcp4131 = 13,
}

/// The wires a part has at most, and what `Avr::part_out` tells.
pub const PART_WIRES: usize = 4;
pub const PART_OUT: usize = 10;

unsafe extern "C" {
    fn ccavr_new(mcu: *const c_char, freq: u32, vcc_mv: u32) -> *mut CcAvr;
    fn ccavr_free(c: *mut CcAvr);
    fn ccavr_load(c: *mut CcAvr, flash: *const u8, size: u32, eeprom: *const u8, esize: u32);
    fn ccavr_run_until(c: *mut CcAvr, until: u64) -> i32;
    fn ccavr_cycle(c: *mut CcAvr) -> u64;
    fn ccavr_ports(c: *mut CcAvr, out: *mut u8);
    fn ccavr_set_pin(c: *mut CcAvr, port: c_char, bit: u32, value: u32);
    fn ccavr_set_adc(c: *mut CcAvr, channel: u32, mv: u32);
    fn ccavr_send(c: *mut CcAvr, byte: u8);
    fn ccavr_take_events(c: *mut CcAvr, out: *mut CcEvent, max: u32) -> u32;
    fn ccavr_take_serial(c: *mut CcAvr, out: *mut u8, max: u32) -> u32;
    fn ccavr_sht3x_add(c: *mut CcAvr, addr: u8) -> i32;
    fn ccavr_sht3x_set(c: *mut CcAvr, addr: u8, present: i32, temp_c: f64, rh: f64);
    fn ccavr_eeprom_add(c: *mut CcAvr, addr: u8, any: i32, size: u32, page: u32) -> i32;
    fn ccavr_eeprom_set(c: *mut CcAvr, addr: u8, present: i32, wp: i32);
    fn ccavr_eeprom_mem(c: *mut CcAvr, addr: u8, size: *mut u32, writes: *mut u32) -> *mut u8;
    fn ccavr_chip_add(c: *mut CcAvr, kind: i32, addr: u8) -> i32;
    fn ccavr_chip_set(c: *mut CcAvr, addr: u8, powered: i32, present: i32, inputs: *const f64, n: i32);
    fn ccavr_chip_out(c: *mut CcAvr, addr: u8, out: *mut f64) -> i32;
    fn ccavr_chip_mem(c: *mut CcAvr, addr: u8, size: *mut u32, writes: *mut u32) -> *mut u8;
    fn ccavr_part_add(c: *mut CcAvr, kind: i32, ports: *const u8, bits: *const u8, num: u32) -> i32;
    fn ccavr_part_set(c: *mut CcAvr, id: i32, powered: i32, inputs: *const f64, n: i32);
    fn ccavr_part_out(c: *mut CcAvr, id: i32, out: *mut f64);
    fn ccavr_part_mem(c: *mut CcAvr, id: i32, size: *mut u32, writes: *mut u32) -> *mut u8;
    fn ccavr_part_on(c: *mut CcAvr, port: u8, bit: u8) -> i32;
}

/// simavr's states of the core (`cpu_Done`, `cpu_Crashed`: it stopped).
const CPU_DONE: i32 = 6;
const CPU_CRASHED: i32 = 7;

/// The ports read from the chip, in this order (the ATmega328 has B, C, D; the ATmega2560 all of them): as c/glue.c has them.
pub const PORTS: [char; 11] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J', 'K', 'L'];

/// One change of a pin the program drives: when (cycles from the start), which (port letter, bit), to what, and whether a timer's
/// compare output (PWM, `tone` on a timer pin) set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinEvent {
    pub cycle: u64,
    pub port: char,
    pub bit: u8,
    pub high: bool,
    pub timer: bool,
}

/// PORTx, DDRx, PINx of each port (`PORTS`; 0 for a port the chip lacks).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ports {
    pub port: [u8; 11],
    pub ddr: [u8; 11],
    pub pin: [u8; 11],
}

fn port_index(p: char) -> usize {
    PORTS.iter().position(|x| *x == p).unwrap_or(0)
}

impl Ports {
    pub fn output(&self, p: char, bit: u8) -> bool {
        self.ddr[port_index(p)] >> bit & 1 == 1
    }
    pub fn high(&self, p: char, bit: u8) -> bool {
        self.port[port_index(p)] >> bit & 1 == 1
    }
}

/// An AVR running a program (one chip; it is let go when dropped).
pub struct Avr {
    c: *mut CcAvr,
    /// The clock (Hz).
    pub freq: u64,
    /// The supply (volts): the level of an output High, the reference of the ADC.
    pub vcc: f64,
    stopped: Option<String>,
}

// the chip's state is only touched through &mut self
unsafe impl Send for Avr {}

impl Drop for Avr {
    fn drop(&mut self) {
        unsafe { ccavr_free(self.c) }
    }
}

impl Avr {
    /// A chip by simavr's name ("atmega328p"), its clock and supply, with `image` in its flash and EEPROM.
    pub fn new(mcu: &str, freq: u64, vcc: f64, image: &Image) -> Result<Avr, String> {
        let name = CString::new(mcu).map_err(|_| "マイコンの名前が読めません".to_string())?;
        let c = unsafe { ccavr_new(name.as_ptr(), freq as u32, (vcc * 1000.0).round() as u32) };
        if c.is_null() {
            return Err(format!("マイコン {mcu} は、まだ動かせません (動かせるのは ATmega328P と ATmega2560 です)"));
        }
        let me = Avr { c, freq, vcc, stopped: None };
        unsafe { ccavr_load(c, image.flash.as_ptr(), image.flash.len() as u32, image.eeprom.as_ptr(), image.eeprom.len() as u32) };
        Ok(me)
    }

    /// The time the chip has run (seconds).
    pub fn time(&self) -> f64 {
        self.cycle() as f64 / self.freq as f64
    }

    pub fn cycle(&self) -> u64 {
        unsafe { ccavr_cycle(self.c) }
    }

    /// Why the chip stopped (it ran off its program, or crashed): None while it runs.
    pub fn stopped(&self) -> Option<&str> {
        self.stopped.as_deref()
    }

    /// Runs the chip until the time `t` (seconds). A chip that has stopped does not run on.
    pub fn run_to(&mut self, t: f64) {
        if self.stopped.is_some() {
            return;
        }
        let until = (t * self.freq as f64).round().max(0.0) as u64;
        match unsafe { ccavr_run_until(self.c, until) } {
            CPU_DONE => self.stopped = Some("プログラムが終わりました (main から戻りました)".into()),
            CPU_CRASHED => self.stopped = Some("プログラムが止まりました (無い番地を読んだ・スタックが溢れたなど)".into()),
            _ => {}
        }
    }

    pub fn ports(&self) -> Ports {
        let mut b = [0u8; 33];
        unsafe { ccavr_ports(self.c, b.as_mut_ptr()) };
        let mut p = Ports::default();
        for k in 0..PORTS.len() {
            (p.port[k], p.ddr[k], p.pin[k]) = (b[k * 3], b[k * 3 + 1], b[k * 3 + 2]);
        }
        p
    }

    /// The level the circuit puts on a pin (read by the program while the pin is an input).
    pub fn set_pin(&mut self, port: char, bit: u8, high: bool) {
        unsafe { ccavr_set_pin(self.c, port as c_char, bit as u32, high as u32) }
    }

    /// The voltage on an ADC input.
    pub fn set_adc(&mut self, channel: u8, volts: f64) {
        unsafe { ccavr_set_adc(self.c, channel as u32, (volts.max(0.0) * 1000.0).round() as u32) }
    }

    /// A byte to the program's serial port (UART0).
    pub fn send(&mut self, byte: u8) {
        unsafe { ccavr_send(self.c, byte) }
    }

    /// An SHT3x temperature and humidity sensor on the chip's I2C bus at the 7-bit address (0x44 with its ADDR pin low, 0x45
    /// high): it answers the program's commands as the real one (c/i2c_parts.c). False when the chip has no I2C or no room is left.
    pub fn add_sht3x(&mut self, addr: u8) -> bool {
        unsafe { ccavr_sht3x_add(self.c, addr) != 0 }
    }

    /// What the SHT3x at `addr` measures now, and whether it answers at all (`present`: powered, on the bus, the bus pulled up).
    pub fn set_sht3x(&mut self, addr: u8, present: bool, temp_c: f64, rh: f64) {
        unsafe { ccavr_sht3x_set(self.c, addr, present as i32, temp_c, rh.clamp(0.0, 100.0)) }
    }

    /// A 24-series serial EEPROM of `size` bytes in pages of `page` (at most 128) on the chip's I2C bus, holding `bytes` (the rest erased,
    /// 0xFF), at the 7-bit address, or at all of 0x50..0x57 (`any`: its address pins are not connected). False when there is no room.
    pub fn add_eeprom(&mut self, addr: u8, any: bool, size: u32, page: u32, bytes: &[u8]) -> bool {
        if unsafe { ccavr_eeprom_add(self.c, addr, any as i32, size, page) } == 0 {
            return false;
        }
        let (mut n, mut w) = (0, 0);
        let mem = unsafe { ccavr_eeprom_mem(self.c, addr, &mut n, &mut w) };
        if !mem.is_null() {
            unsafe { std::slice::from_raw_parts_mut(mem, n as usize) }.iter_mut().zip(bytes).for_each(|(m, b)| *m = *b);
        }
        true
    }

    /// Whether the EEPROM at `addr` answers (powered, on the bus, the bus pulled up) and its WP pin (high: writes do nothing).
    pub fn set_eeprom(&mut self, addr: u8, present: bool, wp: bool) {
        unsafe { ccavr_eeprom_set(self.c, addr, present as i32, wp as i32) }
    }

    /// What the EEPROM at `addr` holds and how many writes it has done (None: no such part).
    pub fn eeprom(&self, addr: u8) -> Option<(&[u8], u32)> {
        let (mut n, mut w) = (0, 0);
        let mem = unsafe { ccavr_eeprom_mem(self.c, addr, &mut n, &mut w) };
        (!mem.is_null()).then(|| (unsafe { std::slice::from_raw_parts(mem, n as usize) }, w))
    }

    /// A register part ([`Chip`]) on the chip's I2C bus at the 7-bit address, holding `bytes` (what `chip_mem` gave before; empty: as it
    /// comes from the factory). False when there is no room.
    pub fn add_chip(&mut self, kind: Chip, addr: u8, bytes: &[u8]) -> bool {
        if unsafe { ccavr_chip_add(self.c, kind as i32, addr) } == 0 {
            return false;
        }
        let (mut n, mut w) = (0, 0);
        let mem = unsafe { ccavr_chip_mem(self.c, addr, &mut n, &mut w) };
        if bytes.len() == n as usize && n > 0 {
            unsafe { std::slice::from_raw_parts_mut(mem, n as usize) }.copy_from_slice(bytes);
        }
        true
    }

    /// What the part at `addr` sees now: whether it has its supply, whether it answers as well (its bus wired and pulled up), and its
    /// pins ([`Chip`]).
    pub fn set_chip(&mut self, addr: u8, powered: bool, present: bool, inputs: &[f64]) {
        unsafe { ccavr_chip_set(self.c, addr, powered as i32, present as i32, inputs.as_ptr(), inputs.len() as i32) }
    }

    /// What the part at `addr` does to its pins now ([`Chip`]; None: no such part).
    pub fn chip_out(&self, addr: u8) -> Option<[f64; CHIP_OUT]> {
        let mut out = [0.0; CHIP_OUT];
        (unsafe { ccavr_chip_out(self.c, addr, out.as_mut_ptr()) } != 0).then_some(out)
    }

    /// What the part at `addr` keeps without its supply, and how often it has changed (the DAC's EEPROM, a clock's registers with its
    /// battery; nothing for the others).
    pub fn chip_mem(&self, addr: u8) -> Option<(&[u8], u32)> {
        let (mut n, mut w) = (0, 0);
        let mem = unsafe { ccavr_chip_mem(self.c, addr, &mut n, &mut w) };
        (!mem.is_null()).then(|| (unsafe { std::slice::from_raw_parts(mem, n as usize) }, w))
    }

    /// A part on the chip's pins ([`PinPart`]; `wires`: the port and bit each of its wires goes to), holding `bytes` (what `part_mem` gave
    /// before; empty: as new). Its number, or None when a wire it needs goes nowhere or there is no room.
    pub fn add_part(&mut self, kind: PinPart, wires: &[Option<(char, u8)>], num: u32, bytes: &[u8]) -> Option<usize> {
        let (mut ports, mut bits) = ([0u8; PART_WIRES], [0u8; PART_WIRES]);
        for (k, w) in wires.iter().take(PART_WIRES).enumerate() {
            if let Some((p, b)) = w {
                (ports[k], bits[k]) = (*p as u8, *b);
            }
        }
        let id = unsafe { ccavr_part_add(self.c, kind as i32, ports.as_ptr(), bits.as_ptr(), num) };
        let id = usize::try_from(id).ok()?;
        let (mut n, mut w) = (0, 0);
        let mem = unsafe { ccavr_part_mem(self.c, id as i32, &mut n, &mut w) };
        if !mem.is_null() && bytes.len() == n as usize {
            unsafe { std::slice::from_raw_parts_mut(mem, n as usize) }.copy_from_slice(bytes);
        }
        Some(id)
    }

    /// Whether a part has its supply, and what it measures now ([`PinPart`]).
    pub fn set_part(&mut self, id: usize, powered: bool, inputs: &[f64]) {
        unsafe { ccavr_part_set(self.c, id as i32, powered as i32, inputs.as_ptr(), inputs.len() as i32) }
    }

    /// What a part does now ([`PinPart`]).
    pub fn part_out(&self, id: usize) -> [f64; PART_OUT] {
        let mut out = [0.0; PART_OUT];
        unsafe { ccavr_part_out(self.c, id as i32, out.as_mut_ptr()) };
        out
    }

    /// What a part holds, and how often that has changed (nothing: None).
    pub fn part_mem(&self, id: usize) -> Option<(&[u8], u32)> {
        let (mut n, mut w) = (0, 0);
        let mem = unsafe { ccavr_part_mem(self.c, id as i32, &mut n, &mut w) };
        (!mem.is_null()).then(|| (unsafe { std::slice::from_raw_parts(mem, n as usize) }, w))
    }

    /// Whether a part's wire is on this pin.
    fn part_on(&self, port: char, bit: u8) -> bool {
        unsafe { ccavr_part_on(self.c, port as u8, bit) != 0 }
    }

    /// The pin changes since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<PinEvent> {
        let mut out = vec![];
        let mut buf = [CcEvent::default(); 1024];
        loop {
            let n = unsafe { ccavr_take_events(self.c, buf.as_mut_ptr(), buf.len() as u32) } as usize;
            out.extend(buf[..n].iter().map(|e| PinEvent { cycle: e.cycle, port: e.port as char, bit: e.bit, high: e.value != 0, timer: e.timer != 0 }));
            if n < buf.len() {
                return out;
            }
        }
    }

    /// The bytes the program sent on UART0 since the last call.
    pub fn take_serial(&mut self) -> Vec<u8> {
        let mut out = vec![];
        let mut buf = [0u8; 4096];
        loop {
            let n = unsafe { ccavr_take_serial(self.c, buf.as_mut_ptr(), buf.len() as u32) } as usize;
            out.extend_from_slice(&buf[..n]);
            if n < buf.len() {
                return out;
            }
        }
    }
}

/// What goes into the chip: the flash from address 0, and the EEPROM's first bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub flash: Vec<u8>,
    pub eeprom: Vec<u8>,
}

/// avr-gcc puts the EEPROM at this address of its own (the flash is below 0x800000, the RAM from 0x800000).
const EEPROM_AT: u32 = 0x81_0000;
const RAM_AT: u32 = 0x80_0000;

/// The program of an ELF file from avr-gcc: each loadable segment at its load address (the `.data` that is copied to the RAM at
/// the start lies in the flash after the code), and the `.eeprom` segment.
pub fn read_elf(b: &[u8]) -> Result<Image, String> {
    let bad = |why: &str| format!("ELF のファイルが読めません: {why}");
    if b.len() < 52 || &b[..4] != b"\x7fELF" {
        return Err(bad("ELF ではありません"));
    }
    if b[4] != 1 || b[5] != 1 {
        return Err(bad("32 ビット・リトルエンディアンの ELF ではありません"));
    }
    let u16_at = |o: usize| b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let u32_at = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if u16_at(18) != Some(83) {
        return Err(bad("AVR のプログラムではありません"));
    }
    let (phoff, phentsize, phnum) = (u32_at(28).unwrap() as usize, u16_at(42).unwrap() as usize, u16_at(44).unwrap() as usize);
    let mut img = Image::default();
    for i in 0..phnum {
        let h = phoff + i * phentsize;
        let (Some(kind), Some(off), Some(paddr), Some(filesz)) = (u32_at(h), u32_at(h + 4), u32_at(h + 12), u32_at(h + 16)) else {
            return Err(bad("プログラムヘッダが途中で切れています"));
        };
        if kind != 1 || filesz == 0 {
            continue;
        }
        let data = b.get(off as usize..(off + filesz) as usize).ok_or_else(|| bad("セグメントがファイルの外にあります"))?;
        let (to, at) = if paddr >= EEPROM_AT {
            (&mut img.eeprom, paddr - EEPROM_AT)
        } else if paddr >= RAM_AT {
            continue;
        } else {
            (&mut img.flash, paddr)
        };
        let end = at as usize + data.len();
        if to.len() < end {
            to.resize(end, 0xff);
        }
        to[at as usize..end].copy_from_slice(data);
    }
    if img.flash.is_empty() {
        return Err(bad("フラッシュに入れる中身がありません"));
    }
    Ok(img)
}

/// An Arduino board: its chip, clock and supply, and its pins by Arduino's numbers (D0.., then A0..).
pub struct BoardDef {
    pub name: &'static str,
    /// simavr's name of the chip.
    pub mcu: &'static str,
    pub freq: u64,
    pub vcc: f64,
    /// The port and bit of each pin (None: an ADC input only, A6 and A7 of the Nano).
    pub ports: &'static [Option<(char, u8)>],
    /// The number of the first analog pin (A0); A0.. are the ADC's channels 0.. in order.
    pub a0: u8,
    /// The ADC channel of each pin, where the analog inputs are pins of their own (empty: A0.. from `a0`; the ATtiny85's ADC0..3
    /// are PB5, PB2, PB4, PB3).
    pub adc_of: &'static [Option<u8>],
    /// A chip with no UART: the pin its Serial sends on in software (ATTinyCore's Serial on the ATtiny85: PB0), read back into
    /// `Board::serial` at the speed `Board::set_soft_baud` gives.
    pub soft_tx: Option<(char, u8)>,
}

impl BoardDef {
    pub fn pins(&self) -> usize {
        self.ports.len()
    }

    /// The port and bit of a pin.
    pub fn port_bit(&self, pin: u8) -> Option<(char, u8)> {
        self.ports.get(pin as usize).copied().flatten()
    }

    /// The ADC channel of a pin (A0..).
    pub fn adc(&self, pin: u8) -> Option<u8> {
        if !self.adc_of.is_empty() {
            return self.adc_of.get(pin as usize).copied().flatten();
        }
        (pin >= self.a0 && (pin as usize) < self.pins()).then(|| pin - self.a0)
    }
}

const fn p(port: char, bit: u8) -> Option<(char, u8)> {
    Some((port, bit))
}

/// Arduino Nano (ATmega328P, 16 MHz, 5 V): D0..D13, A0..A7 (A6 and A7 are only ADC inputs).
pub static NANO: BoardDef = BoardDef {
    name: "Arduino Nano",
    mcu: "atmega328p",
    freq: 16_000_000,
    vcc: 5.0,
    a0: 14,
    adc_of: &[],
    soft_tx: None,
    ports: &[
        p('D', 0), p('D', 1), p('D', 2), p('D', 3), p('D', 4), p('D', 5), p('D', 6), p('D', 7),
        p('B', 0), p('B', 1), p('B', 2), p('B', 3), p('B', 4), p('B', 5),
        p('C', 0), p('C', 1), p('C', 2), p('C', 3), p('C', 4), p('C', 5), None, None,
    ],
};

/// Arduino Uno (ATmega328P, 16 MHz, 5 V): the Nano's chip with A0..A5 only (its package has no ADC6 and ADC7).
pub static UNO: BoardDef = BoardDef {
    name: "Arduino Uno",
    mcu: "atmega328p",
    freq: 16_000_000,
    vcc: 5.0,
    a0: 14,
    adc_of: &[],
    soft_tx: None,
    ports: &[
        p('D', 0), p('D', 1), p('D', 2), p('D', 3), p('D', 4), p('D', 5), p('D', 6), p('D', 7),
        p('B', 0), p('B', 1), p('B', 2), p('B', 3), p('B', 4), p('B', 5),
        p('C', 0), p('C', 1), p('C', 2), p('C', 3), p('C', 4), p('C', 5),
    ],
};

/// Arduino Mega 2560 (ATmega2560, 16 MHz, 5 V): D0..D53, A0..A15 (Arduino's pins_arduino.h of the mega variant).
pub static MEGA: BoardDef = BoardDef {
    name: "Arduino Mega 2560",
    mcu: "atmega2560",
    freq: 16_000_000,
    vcc: 5.0,
    a0: 54,
    adc_of: &[],
    soft_tx: None,
    ports: &[
        // D0..D13
        p('E', 0), p('E', 1), p('E', 4), p('E', 5), p('G', 5), p('E', 3), p('H', 3), p('H', 4), p('H', 5), p('H', 6),
        p('B', 4), p('B', 5), p('B', 6), p('B', 7),
        // D14..D21: the serial ports 3, 2, 1 and I2C
        p('J', 1), p('J', 0), p('H', 1), p('H', 0), p('D', 3), p('D', 2), p('D', 1), p('D', 0),
        // D22..D29, D30..D37
        p('A', 0), p('A', 1), p('A', 2), p('A', 3), p('A', 4), p('A', 5), p('A', 6), p('A', 7),
        p('C', 7), p('C', 6), p('C', 5), p('C', 4), p('C', 3), p('C', 2), p('C', 1), p('C', 0),
        // D38..D41, D42..D49, D50..D53 (SPI)
        p('D', 7), p('G', 2), p('G', 1), p('G', 0),
        p('L', 7), p('L', 6), p('L', 5), p('L', 4), p('L', 3), p('L', 2), p('L', 1), p('L', 0),
        p('B', 3), p('B', 2), p('B', 1), p('B', 0),
        // A0..A15
        p('F', 0), p('F', 1), p('F', 2), p('F', 3), p('F', 4), p('F', 5), p('F', 6), p('F', 7),
        p('K', 0), p('K', 1), p('K', 2), p('K', 3), p('K', 4), p('K', 5), p('K', 6), p('K', 7),
    ],
};

/// What a pin does for the circuit over a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinOut {
    /// An input (left to the circuit).
    Input,
    /// An input with the chip's pull-up.
    Pullup,
    /// An output at this share of the supply (0 or 1).
    Out(f64),
    /// An output switching between Low and High: High for `duty` of each period, `hz` times a second (PWM, `tone`).
    Pwm { duty: f64, hz: f64 },
}

/// The slowest switching taken as pulses (`PinOut::Pwm`); a slower one is followed step by step (a millisecond each)...
pub const PWM_MIN_HZ: f64 = 100.0;
/// ...but for narrow pulses down to `NARROW_MIN_HZ`: a pin whose shorter part of the period is under `NARROW_S` (a servo's
/// 0.5 to 2.4 ms every 20 ms) would be caught by the steps only now and then. A 50 Hz square wave (10 ms each way) is followed.
pub const NARROW_MIN_HZ: f64 = 20.0;
pub const NARROW_S: f64 = 5e-3;

/// Whether a pin switching at `hz` with `duty` is given to the circuit as pulses (`PWM_MIN_HZ`, `NARROW_S`).
fn pulses(duty: f64, hz: f64) -> bool {
    hz >= PWM_MIN_HZ || hz >= NARROW_MIN_HZ && duty.min(1.0 - duty) / hz < NARROW_S
}

/// ATtiny85 (8 MHz from its own oscillator, 5 V) as ATTinyCore numbers its pins: 0..5 are PB0..PB5 (PB5 is RESET unless a fuse
/// frees it); A0..A3 are ADC0..3 on PB5, PB2, PB4, PB3. Its Serial is sent in software on PB0 (AIN0).
pub static TINY85: BoardDef = BoardDef {
    name: "ATtiny85",
    mcu: "attiny85",
    freq: 8_000_000,
    vcc: 5.0,
    a0: 6,
    adc_of: &[None, None, Some(1), Some(3), Some(2), Some(0)],
    soft_tx: Some(('B', 0)),
    ports: &[p('B', 0), p('B', 1), p('B', 2), p('B', 3), p('B', 4), p('B', 5)],
};

/// The bytes a pin sends as a UART in software (8N1, idle High): its changes kept until a whole frame has passed.
#[derive(Debug)]
struct SoftUart {
    baud: u32,
    edges: std::collections::VecDeque<(u64, bool)>,
}

impl SoftUart {
    /// The frames done by the cycle `now`, read at the middle of each bit.
    fn take(&mut self, now: u64, freq: u64) -> Vec<u8> {
        let bit = freq as f64 / self.baud.max(1) as f64;
        let mut out = vec![];
        loop {
            // the line is idle (High) until a fall: the start bit
            while self.edges.front().is_some_and(|e| e.1) {
                self.edges.pop_front();
            }
            let Some(&(start, _)) = self.edges.front() else { break };
            if (now as f64) < start as f64 + 10.0 * bit {
                break;
            }
            let level = |t: f64| self.edges.iter().take_while(|e| e.0 as f64 <= t).last().is_none_or(|e| e.1);
            // a start bit still Low at its middle, as a UART checks: a glitch (the pin made an output, Low for an instant before
            // Serial.begin sets it High) is no frame
            if level(start as f64 + 0.5 * bit) {
                self.edges.pop_front();
                continue;
            }
            out.push((0..8).fold(0u8, |b, k| b | (u8::from(level(start as f64 + (1.5 + k as f64) * bit)) << k)));
            // the frame's changes are used: the stop bit (High) is where the next one starts from
            let end = start as f64 + 9.5 * bit;
            while self.edges.front().is_some_and(|e| (e.0 as f64) <= end) {
                self.edges.pop_front();
            }
        }
        out
    }
}

/// A pin's last edges (cycles), its level, and the duty and frequency of its last whole period.
#[derive(Clone, Copy, Debug, Default)]
struct Edges {
    level: bool,
    rise: Option<u64>,
    fall: Option<u64>,
    pwm: Option<(f64, f64)>,
}

/// An Arduino board running its program beside the circuit.
pub struct Board {
    pub def: &'static BoardDef,
    pub avr: Avr,
    /// What the program sent on Serial (the oldest cut off past `SERIAL_MAX`).
    pub serial: String,
    edges: Vec<Edges>,
    /// What the serial monitor sent and the chip has not been given yet (`BYTES_PER_STEP` a step).
    input: std::collections::VecDeque<u8>,
    /// The Serial sent in software (`BoardDef::soft_tx`).
    soft: Option<SoftUart>,
}

/// The most text the serial window keeps.
const SERIAL_MAX: usize = 20_000;

/// The bytes of the serial monitor's text given to the chip each step.
const BYTES_PER_STEP: usize = 8;

impl Board {
    /// Text from the serial monitor to the program (`Serial.read`): given to the chip over the next steps.
    pub fn send_text(&mut self, text: &str) {
        self.input.extend(text.bytes());
    }

    pub fn new(def: &'static BoardDef, image: &Image) -> Result<Board, String> {
        let avr = Avr::new(def.mcu, def.freq, def.vcc, image)?;
        let soft = def.soft_tx.map(|_| SoftUart { baud: 9600, edges: Default::default() });
        Ok(Board { def, avr, serial: String::new(), edges: vec![Edges::default(); def.pins()], input: Default::default(), soft })
    }

    /// The speed the program's Serial sends at in software (`Serial.begin(…)`), on a chip with no UART (9600 until said).
    pub fn set_soft_baud(&mut self, baud: u32) {
        if let Some(s) = self.soft.as_mut() {
            s.baud = baud;
        }
    }

    fn push_serial(&mut self, text: &[u8]) {
        if text.is_empty() {
            return;
        }
        self.serial.push_str(&String::from_utf8_lossy(text));
        if self.serial.len() > SERIAL_MAX {
            let mut cut = self.serial.len() - SERIAL_MAX;
            while !self.serial.is_char_boundary(cut) {
                cut += 1;
            }
            self.serial.drain(..cut);
        }
    }

    /// Runs the chip to the time `t` with the circuit's voltages on its pins now (`volts(pin)`: an input is High above half the
    /// supply; A0.. also go to the ADC), and gives what each pin (D0.., A0..: `BoardDef`) does for the circuit: an output switching
    /// steadily at `PWM_MIN_HZ` or faster (PWM, `tone`) is `PinOut::Pwm` with its last whole period's duty and frequency (the
    /// circuit is given the pulses: the step is too long to follow them), any other output its level at the end of the step.
    pub fn advance(&mut self, t: f64, volts: impl Fn(u8) -> f64) -> Vec<PinOut> {
        // what the serial monitor sent, a few bytes a step (the chip's UART keeps 64; a byte takes 87 µs at 115200 baud)
        for _ in 0..BYTES_PER_STEP {
            let Some(b) = self.input.pop_front() else { break };
            self.avr.send(b);
        }
        let before = self.avr.ports();
        let def = self.def;
        for pin in 0..def.pins() as u8 {
            let v = volts(pin);
            if let Some((p, b)) = def.port_bit(pin)
                && !before.output(p, b)
            {
                self.avr.set_pin(p, b, v > self.avr.vcc / 2.0);
            }
            if let Some(ch) = def.adc(pin) {
                self.avr.set_adc(ch, v);
            }
        }
        let start = self.avr.cycle();
        self.avr.run_to(t);
        let end = self.avr.cycle().max(start + 1);
        let events = self.avr.take_events();
        let mut text = self.avr.take_serial();
        if let (Some(soft), Some((p, b))) = (self.soft.as_mut(), def.soft_tx) {
            soft.edges.extend(events.iter().filter(|e| e.port == p && e.bit == b && !e.timer).map(|e| (e.cycle, e.high)));
            text.extend(soft.take(end, self.avr.freq));
        }
        self.push_serial(&text);
        let after = self.avr.ports();
        let mut out = vec![PinOut::Input; def.pins()];
        for (pin, o) in out.iter_mut().enumerate() {
            let Some((p, b)) = def.port_bit(pin as u8) else { continue };
            let edges = &mut self.edges[pin];
            // while a timer has the pin, only its changes count (simavr also passes on the writes of the port)
            let mine: Vec<&PinEvent> = events.iter().filter(|e| e.port == p && e.bit == b).collect();
            let timer = mine.iter().any(|e| e.timer);
            for e in mine.into_iter().filter(|e| e.timer || !timer) {
                if e.high == edges.level {
                    continue;
                }
                edges.level = e.high;
                if e.high {
                    // a rise ends a period: High from the last rise to the fall between
                    if let (Some(r), Some(f)) = (edges.rise, edges.fall)
                        && f > r
                        && e.cycle > r
                    {
                        let per = (e.cycle - r) as f64;
                        edges.pwm = Some(((f - r) as f64 / per, self.avr.freq as f64 / per));
                    }
                    edges.rise = Some(e.cycle);
                } else {
                    edges.fall = Some(e.cycle);
                }
            }
            *o = if after.output(p, b) {
                let last = edges.rise.max(edges.fall).unwrap_or(0);
                match edges.pwm {
                    // still switching: the last edge within one and a half periods (a part's clock and data are not for the circuit)
                    Some((duty, hz)) if !self.avr.part_on(p, b) && pulses(duty, hz) && ((end - last) as f64) < 1.5 * self.avr.freq as f64 / hz => {
                        PinOut::Pwm { duty: (duty * 1000.0).round() / 1000.0, hz: hz.round() }
                    }
                    _ => PinOut::Out(after.high(p, b) as u8 as f64),
                }
            } else if after.high(p, b) {
                PinOut::Pullup
            } else {
                PinOut::Input
            };
            if !after.output(p, b) {
                *edges = Edges::default();
            }
        }
        out
    }
}
