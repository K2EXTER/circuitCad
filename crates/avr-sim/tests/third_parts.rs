//! The third batch of parts (ADS1015, TMP117, MCP9808, MCP23008, BMP280, VEML7700 on I2C, MCP3202 and MCP4131 on SPI), spoken to by a sketch
//! (tests/firmware/third_parts.ino → third_parts.elf, built by arduino-cli).

use avr_sim::{Board, Chip, NANO, PinPart, read_elf};

#[test]
fn the_third_batch_answers_a_sketch() {
    let mut n = Board::new(&NANO, &read_elf(include_bytes!("firmware/third_parts.elf")).unwrap()).unwrap();
    let (sck, mosi, miso) = (Some(('B', 5)), Some(('B', 3)), Some(('B', 4)));
    let adc = n.avr.add_part(PinPart::Mcp3202, &[Some(('B', 2)), sck, mosi, miso], 0, &[]).unwrap();
    let pot = n.avr.add_part(PinPart::Mcp4131, &[Some(('B', 1)), sck, mosi], 0, &[]).unwrap();
    for (chip, addr) in [(Chip::Ads1015, 0x48), (Chip::Tmp117, 0x49), (Chip::Mcp9808, 0x18), (Chip::Mcp23008, 0x20), (Chip::Bmp280, 0x76), (Chip::Veml7700, 0x10)] {
        assert!(n.avr.add_chip(chip, addr, &[]));
    }
    let mut taps: Vec<(f64, f64)> = vec![];
    for k in 1..=2500 {
        let a = &mut n.avr;
        a.set_part(adc, true, &[2.5, 1.0, 5.0]);
        a.set_part(pot, true, &[]);
        a.set_chip(0x48, true, true, &[1.25, 0.0, 0.0, 0.0, 5.0]);
        for t in [0x49, 0x18] {
            a.set_chip(t, true, true, &[25.07]);
        }
        a.set_chip(0x76, true, true, &[25.0, 50.0, 101_325.0]);
        // GP4 high, GP5 and GP6 low, GP7 left to its pull-up (high)
        a.set_chip(0x20, true, true, &[0., 0., 0., 0., 1., 0., 0., 1., 0., 0., 0., 0., 0., 0., 0., 0., 1.]);
        a.set_chip(0x10, true, true, &[1000.0]);
        n.advance(k as f64 * 1e-3, |_| 5.0);
        let o = n.avr.part_out(pot);
        if taps.last() != Some(&(o[0], o[1])) {
            taps.push((o[0], o[1]));
        }
    }
    assert!(n.avr.stopped().is_none());
    let want = [
        // a half and a fifth of the supply; CH0 less CH1, and the other way round (nothing below 0)
        "adc2 2048 819 1228 0",
        "ads 0 1 625 0",
        // 25.0703 deg C in 1/128; ready (0x2000), and read already (avr-gcc asks for the last of the four first)
        "tmp 279 3209 544 8736",
        // shut down again (0x0400) once through, with the high alert (0x8000); the flags gone when they were read
        "once 3072 1024 41984 3072",
        // 25.0625 deg C, above the critical and the upper limit of 0
        "nine 84 1024 49553 3",
        // 25.0, above the upper limit only; the alert on (0x10)
        "half 16784 24 384 0",
        // GP0 and GP2 driven high, GP4 high, GP7 high read as 0
        "port 21 5 240 128",
        // 1000 lux: 0.0672 lux a count, then 2.1504
        "light 0 14880 465 50305",
        "bmp 88 2500 10132 0",
        "end",
    ];
    assert_eq!(n.serial.lines().map(str::trim).collect::<Vec<_>>(), want);
    assert_eq!(taps, [(64.0, 15.0), (32.0, 15.0), (33.0, 15.0), (32.0, 15.0), (31.0, 15.0), (128.0, 15.0), (128.0, 7.0)]);
    // the alerts: the TMP117's was read away, the MCP9808's stays; the port's outputs, and its pull-up
    assert_eq!(n.avr.chip_out(0x18).unwrap()[0], 1.0);
    let port = n.avr.chip_out(0x20).unwrap();
    assert_eq!(port[..8], [3.0, 2.0, 3.0, 2.0, 0.0, 0.0, 0.0, 1.0]);
}
