//! The parts on the chip's own pins (c/pin_parts.c) spoken to by a sketch (tests/firmware/parts.ino → parts.elf, built by arduino-cli).

use avr_sim::{Board, NANO, PinPart, read_elf};

#[test]
fn the_parts_on_the_pins_answer_a_sketch() {
    let mut n = Board::new(&NANO, &read_elf(include_bytes!("firmware/parts.elf")).unwrap()).unwrap();
    let (sck, mosi, miso) = (Some(('B', 5)), Some(('B', 3)), Some(('B', 4)));
    let (load, clk, din) = (Some(('C', 3)), Some(('C', 1)), Some(('C', 2)));
    let mut add = |k, w: &[Option<(char, u8)>], num| n.avr.add_part(k, w, num, &[]).unwrap();
    let adc = add(PinPart::Mcp3008, &[Some(('B', 2)), sck, mosi, miso], 0);
    let ee = add(PinPart::Eeprom25lc256, &[Some(('B', 1)), sck, mosi, miso], 0);
    let ram = add(PinPart::Sram23lc1024, &[Some(('B', 0)), sck, mosi, miso], 0);
    let first = add(PinPart::Max7219, &[load, clk, din], 0);
    let second = add(PinPart::Max7219, &[load, clk, None], first as u32 + 1);
    let (t1, t2) = (add(PinPart::Ds18b20, &[Some(('D', 2))], 0x55), add(PinPart::Ds18b20, &[Some(('D', 2))], 0x5A));
    let dht = add(PinPart::Dht22, &[Some(('D', 3))], 0);
    let leds = add(PinPart::Ws2812b, &[Some(('D', 6))], 2);
    let sonar = add(PinPart::HcSr04, &[Some(('D', 4)), Some(('D', 5))], 0);
    let scale = add(PinPart::Hx711, &[Some(('C', 0)), Some(('C', 4))], 0);
    for k in 1..=4500 {
        let a = &mut n.avr;
        a.set_part(adc, true, &[1.25, 5.0, 2.0, 0.0, 0.0, 0.0, 0.0, 3.0, 5.0]);
        a.set_part(dht, true, &[-7.3, 61.4]);
        a.set_part(sonar, true, &[1.23]);
        a.set_part(scale, true, &[2.502, 2.5, 2.5, 2.52, 5.0, 0.0]);
        for p in [ee, ram, first, second, leds] {
            a.set_part(p, true, &[]);
        }
        a.set_part(t1, true, &[21.56, 1.0]);
        a.set_part(t2, true, &[-10.0, 1.0]);
        // the one wire is pulled up, every other input reads low
        n.advance(k as f64 * 1e-3, |pin| if pin == 2 { 5.0 } else { 0.0 });
    }
    assert!(n.avr.stopped().is_none());
    let want = [
        // CH0 at 1.25 V, CH1 at the reference, CH7; CH0 - CH1 is below nothing
        "adc 256 1023 614 0",
        "ee 0 0 0 0",
        "wren 2 0 0 0",
        // writing (WIP; WEL is gone when it is over): the second byte went to the start of the page
        "page 1 11 255 22",
        "ram 77 88 64 0",
        "ow 2 0 90 85",
        // 85 degrees until the first conversion
        "conv 1360 1 1 0",
        "temp -160 345 0 0",
        // (it does not answer in its first second)
        "dht 0 1 614 -32695",
        "sonar 123 7093 0 0",
        // (pulseIn counts a little less than the 7134 us: the clock's interrupts)
        // 2 mV x 128 of 5 V; the other channel, asked for with the second reading, comes with the third: -20 mV x 32
        "scale 858993 858993 -2147484 0",
        "end",
    ];
    assert_eq!(n.serial.lines().map(str::trim).collect::<Vec<_>>(), want);
    // Code B: 5, and A's place (-) with its point; digits past the scan limit are dark. The second in the chain: dots as written
    let (a, b) = (n.avr.part_out(first), n.avr.part_out(second));
    assert_eq!((a[0], a[3], a[8], a[9]), (0x5b as f64, 0x81 as f64, 4.0, 15.0 / 32.0));
    assert_eq!((b[0], b[3], b[8], b[9]), (0x81 as f64, 0x42 as f64, 8.0, 31.0 / 32.0));
    // the third colour has no LED to go to
    assert_eq!(n.avr.part_mem(leds).unwrap().0, [1, 2, 3, 255, 0, 128]);
}
