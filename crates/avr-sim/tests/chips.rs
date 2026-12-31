//! The register parts on the Nano's I2C bus (c/i2c_chips.c) read and written by a sketch with Wire alone (tests/firmware/chips.ino →
//! chips.elf, built by arduino-cli): what the sketch prints, and what the parts do to their pins.

use avr_sim::{Board, Chip, NANO, read_elf};

const CHIPS: &[u8] = include_bytes!("firmware/chips.elf");

struct Seen {
    serial: Vec<String>,
    /// The clock's SQW/INT pin: when it first went low (s).
    int_low: Option<f64>,
    inta_low: bool,
    chip: Board,
}

fn run(clock: Chip, seconds: f64) -> Seen {
    let mut n = Board::new(&NANO, &read_elf(CHIPS).unwrap()).unwrap();
    for (k, a) in [(Chip::Mcp4725, 0x60), (Chip::Ads1115, 0x48), (Chip::Mcp23017, 0x20), (clock, 0x68)] {
        assert!(n.avr.add_chip(k, a, &[]));
    }
    let (mut int_low, mut inta_low) = (None, false);
    for k in 1..=(seconds * 1e3) as usize {
        let t = k as f64 * 1e-3;
        n.avr.set_chip(0x60, true, true, &[]);
        n.avr.set_chip(0x48, true, true, &[2.0, 1.25, 0.0, 0.0, 5.0]);
        // GPA1 pulled up, GPA2 high, GPB0 goes high while the sketch waits for it
        let mut io = [0.0; 17];
        (io[1], io[2], io[16]) = (1.0, 1.0, 1.0);
        io[8] = f64::from(u8::from(n.serial.contains("port")));
        n.avr.set_chip(0x20, true, true, &io);
        n.avr.set_chip(0x68, true, true, &[-3.5]);
        n.advance(t, |_| 5.0);
        if n.avr.chip_out(0x68).unwrap()[0] == 0.0 {
            int_low.get_or_insert(t);
        }
        inta_low |= n.avr.chip_out(0x20).unwrap()[17] == 0.0;
    }
    assert!(n.avr.stopped().is_none());
    Seen { serial: n.serial.lines().map(|l| l.trim().to_string()).collect(), int_low, inta_low, chip: n }
}

#[test]
fn the_ds3231_and_the_others_answer_a_sketch() {
    let s = run(Chip::Ds3231, 8.0);
    let want = [
        // the DAC: ready, freshly powered, the middle, and the same kept
        "dac C0 80 0 8 0",
        "fast C0 40 0 8 0",
        "busy 40",
        "kept C0 C0 0 C 0",
        // the ADC: 1.25 V of 4.096 V is 10000, 0.75 V of 2.048 V is 12000
        "busy 53 83",
        "done D3 83",
        "ain1 27 10",
        "diff 2E E0",
        "port 7 0",
        "intf 1",
        "cap 1",
        "intf 0",
        // 28 February 2028 is a Monday here (day 1): the 29th
        "time 1 0 0 2 29 2 28",
        "time 0 0 52 6 1 81 0",
        // control and status as they come, the ageing offset, -3.5 deg C
        "temp 1C 88 0 FC 80",
        "stat 0",
        "end",
    ];
    assert_eq!(s.serial, want);
    // the DAC's output, and its EEPROM
    assert_eq!(s.chip.avr.chip_out(0x60).unwrap()[..2], [0.75, 0.0]);
    assert_eq!(s.chip.avr.chip_mem(0x60).unwrap(), (&[0x0C, 0x00][..], 1));
    // the port: GPA0 driven high, GPA1 pulled up, the rest inputs; INTB fell with GPB0
    assert_eq!(s.chip.avr.chip_out(0x20).unwrap()[..3], [3.0, 1.0, 0.0]);
    assert!(s.inta_low);
    // the alarm at the third second after midnight, on the INT pin: about 4.3 s of delays, then the rest of the three seconds
    let t = s.int_low.unwrap();
    assert!((6.5..7.8).contains(&t), "{t}");
}

#[test]
fn the_ds1307_is_halted_until_it_is_set() {
    let s = run(Chip::Ds1307, 5.0);
    let time: Vec<&String> = s.serial.iter().filter(|l| l.starts_with("time")).collect();
    // (no century bit: the year rolls over to 00)
    assert_eq!(time, ["time 1 0 0 2 29 2 28", "time 0 0 52 6 1 1 0"]);
    let mut n = Board::new(&NANO, &read_elf(CHIPS).unwrap()).unwrap();
    n.avr.add_chip(Chip::Ds1307, 0x68, &[]);
    n.avr.set_chip(0x68, true, false, &[]);
    n.advance(5.0, |_| 5.0);
    n.avr.set_chip(0x68, true, false, &[]);
    assert_eq!(n.avr.chip_mem(0x68).unwrap().0[0], 0x80);
    // not answering: every read of the sketch's comes back empty
    assert!(n.serial.contains("time none"), "{}", n.serial);
}
