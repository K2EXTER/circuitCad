//! The twelve-bit ADCs and DACs on SPI and the TMP102 and the MCP3421 on I2C, spoken to by a sketch (tests/firmware/more_parts.ino →
//! more_parts.elf, built by arduino-cli).

use avr_sim::{Board, Chip, NANO, PinPart, read_elf};

#[test]
fn the_twelve_bit_converters_and_the_new_i2c_parts_answer_a_sketch() {
    let mut n = Board::new(&NANO, &read_elf(include_bytes!("firmware/more_parts.elf")).unwrap()).unwrap();
    let (sck, mosi, miso) = (Some(('B', 5)), Some(('B', 3)), Some(('B', 4)));
    let mut add = |k, w: &[Option<(char, u8)>]| n.avr.add_part(k, w, 0, &[]).unwrap();
    let adc8 = add(PinPart::Mcp3208, &[Some(('B', 2)), sck, mosi, miso]);
    let adc4 = add(PinPart::Mcp3204, &[Some(('B', 1)), sck, mosi, miso]);
    let dac = add(PinPart::Mcp4922, &[Some(('B', 0)), sck, mosi, Some(('D', 7))]);
    assert!(n.avr.add_chip(Chip::Tmp102, 0x48, &[]) && n.avr.add_chip(Chip::Mcp3421, 0x68, &[]));
    let (mut out, mut alert) = (vec![], None);
    for k in 1..=1200 {
        let a = &mut n.avr;
        a.set_part(adc8, true, &[1.25, 0.5, 2.0, 0.0, 0.0, 3.0, 0.0, 5.0, 5.0]);
        a.set_part(adc4, true, &[0.1, 0.2, 0.7, 0.4, 0.0, 0.0, 0.0, 0.0, 2.5]);
        a.set_part(dac, true, &[5.0, 2.0, 1.0, 1.0]);
        a.set_chip(0x48, true, true, &[25.07]);
        a.set_chip(0x68, true, true, &[0.0125]);
        n.advance(k as f64 * 1e-3, |_| 5.0);
        let o = n.avr.part_out(dac);
        if out.last().is_none_or(|(_, l): &(usize, [f64; 4])| *l != o[..4]) {
            out.push((k, [o[0], o[1], o[2], o[3]]));
        }
        if n.avr.chip_out(0x48).unwrap()[0] == 1.0 {
            alert.get_or_insert(k);
        }
    }
    assert!(n.avr.stopped().is_none());
    let want = [
        // a quarter, three fifths and all of the reference; CH0 less CH1
        "adc8 1024 2457 4095 614",
        "adc4 327 655 491 0",
        // 25.0625 deg C is 401 sixteenths
        "tmp 6416 24736 19200 20480",
        // the same in thirteen bits (the lowest bit says so); past its limit AL reads 0
        "wide 3209 24720 0 0",
        "once 1 0 1 6416",
        // 12.5 mV in steps of 1 mV, new (RDY 0) and then read already
        "delta 13 16 144 0",
        // eighteen bits, eight times: 6400 steps; not ready after 100 ms (the old result again), ready after 300
        "fine 13 143 6400 15",
        "end",
    ];
    assert_eq!(n.serial.lines().map(str::trim).collect::<Vec<_>>(), want);
    // the DAC: off (both at twice nothing), then both at once as LDAC falls: A a half, B a half (a quarter, twice); at last B at its top
    let levels: Vec<[f64; 4]> = out.iter().map(|o| o.1).collect();
    assert_eq!(levels, [[0.0, 0.0, 0.0, 0.0], [0.5, 1.0, 0.5, 1.0], [0.5, 1.0, 4095.0 / 4096.0, 1.0]]);
    assert!((99..=102).contains(&out[1].0), "{out:?}");
    assert!(alert.is_some());
}
