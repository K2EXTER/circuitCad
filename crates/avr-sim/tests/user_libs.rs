//! The parts through the libraries most sketches use, not only through sketches written by their data sheets. Ignored: the ELFs hold the
//! libraries' code and are not in the repository. To run them, get the libraries named in `firmware/user_libs_*.ino`, build with
//! `arduino-cli compile -b arduino:avr:nano --libraries DIR --output-dir OUT SKETCH`, put `user_libs_pins.elf` and `user_libs_i2c.elf` into
//! `microohm-meter/arduino-libs-elf/` (or the folder USER_LIBS_ELF names), and `cargo test -p avr-sim --test user_libs -- --ignored`.

use avr_sim::{Board, Chip, NANO, PinPart, read_elf};

fn board(name: &str) -> Board {
    let dir = std::env::var("USER_LIBS_ELF").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../microohm-meter/arduino-libs-elf").into());
    let elf = std::fs::read(std::path::Path::new(&dir).join(name)).expect("the ELF is built by hand: see the top of this file");
    Board::new(&NANO, &read_elf(&elf).unwrap()).unwrap()
}

fn lines(n: &Board) -> Vec<&str> {
    n.serial.lines().map(str::trim).collect()
}

#[test]
#[ignore = "needs ELFs that hold the libraries' code (see the top of the file)"]
fn the_libraries_speak_to_the_parts_on_the_pins() {
    let mut n = board("user_libs_pins.elf");
    let mut add = |k, w: &[Option<(char, u8)>], num| n.avr.add_part(k, w, num, &[]).unwrap();
    let (load, clk, din) = (Some(('C', 3)), Some(('C', 1)), Some(('C', 2)));
    let adc = add(PinPart::Mcp3008, &[Some(('B', 2)), Some(('B', 5)), Some(('B', 3)), Some(('B', 4))], 0);
    let first = add(PinPart::Max7219, &[load, clk, din], 0);
    let second = add(PinPart::Max7219, &[load, clk, None], first as u32 + 1);
    let (t1, t2) = (add(PinPart::Ds18b20, &[Some(('D', 2))], 0x55), add(PinPart::Ds18b20, &[Some(('D', 2))], 0x5A));
    let dht = add(PinPart::Dht22, &[Some(('D', 3))], 0);
    let leds = add(PinPart::Ws2812b, &[Some(('D', 6))], 2);
    let sonar = add(PinPart::HcSr04, &[Some(('D', 4)), Some(('D', 5))], 0);
    let scale = add(PinPart::Hx711, &[Some(('C', 0)), Some(('C', 4))], 0);
    for k in 1..=6000 {
        let a = &mut n.avr;
        a.set_part(adc, true, &[1.25, 5.0, 2.0, 0.0, 0.0, 0.0, 0.0, 3.0, 5.0]);
        a.set_part(dht, true, &[-7.3, 61.4]);
        a.set_part(sonar, true, &[1.23]);
        a.set_part(scale, true, &[2.502, 2.5, 2.5, 2.52, 5.0, 0.0]);
        for p in [first, second, leds] {
            a.set_part(p, true, &[]);
        }
        a.set_part(t1, true, &[21.56, 1.0]);
        a.set_part(t2, true, &[-10.0, 1.0]);
        n.advance(k as f64 * 1e-3, |pin| if pin == 2 { 5.0 } else { 0.0 });
    }
    assert!(n.avr.stopped().is_none());
    // (NewPing counts 57 us a centimetre, the data sheet 58: 123 cm reads 125)
    let want = ["found 2", "ds -10.00 21.56", "dht -7.3 61.4", "cm 125", "adc 256 614", "hx 858993 859.0", "858993", "end"];
    assert_eq!(lines(&n), want);
    let (a, b) = (n.avr.part_out(first), n.avr.part_out(second));
    // 7 with its point, H; one dot of a matrix (row 3, column 1)
    assert_eq!((a[2], a[0], b[3]), (0xf0 as f64, 0x37 as f64, 0x40 as f64));
    assert_eq!(n.avr.part_mem(leds).unwrap().0, [1, 2, 3, 0, 255, 128]);
}

#[test]
#[ignore = "needs ELFs that hold the libraries' code (see the top of the file)"]
fn the_libraries_speak_to_the_parts_on_the_bus() {
    let mut n = board("user_libs_i2c.elf");
    let world: [(Chip, u8, &[f64]); 4] = [(Chip::Bme280, 0x76, &[23.5, 45.0, 101_325.0]), (Chip::Bh1750, 0x23, &[100.0]), (Chip::Pca9685, 0x40, &[]), (Chip::Ds3231, 0x68, &[23.5])];
    for (k, a, _) in world {
        assert!(n.avr.add_chip(k, a, &[]));
    }
    for k in 1..=5000 {
        for (_, a, v) in world {
            n.avr.set_chip(a, true, true, v);
        }
        n.advance(k as f64 * 1e-3, |_| 5.0);
    }
    assert!(n.avr.stopped().is_none());
    let want = ["bme 1", "air 23.5 45.0 1013.2", "light 1 100", "pwm 307", "rtc 110", "2027-03-01 00:00:00", "23.50", "end"];
    assert_eq!(lines(&n), want);
    let out = n.avr.chip_out(0x40).unwrap();
    assert!((out[16] - 50.0).abs() < 2.0 && (out[0] - 307.0 / 4096.0).abs() < 1e-9 && out[1] == 1.0, "{out:?}");
    // a servo's middle
    assert!((out[2] / out[16] - 1.5e-3).abs() < 6e-5, "{out:?}");
}
