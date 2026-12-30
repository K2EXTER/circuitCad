//! 24-series serial EEPROMs on the Nano's I2C bus (c/i2c_parts.c), written and read by a sketch with Wire alone
//! (tests/firmware/eeprom.ino → eeprom.elf, built by arduino-cli).

use avr_sim::{Board, NANO, read_elf};

const EEPROM: &[u8] = include_bytes!("firmware/eeprom.elf");

fn run(size: u32, wp: bool, present: bool, bytes: &[u8]) -> Board {
    let mut n = Board::new(&NANO, &read_elf(EEPROM).unwrap()).unwrap();
    let small = size == 256;
    assert!(n.avr.add_eeprom(0x50, small, size, if small { 8 } else { 64 }, bytes));
    n.avr.set_eeprom(0x50, present, wp);
    for k in 1..400 {
        n.advance(k as f64 * 1e-3, |p| if p == 2 && small { 0.0 } else { 5.0 });
    }
    assert!(n.avr.stopped().is_none());
    n
}

#[test]
fn a_page_is_written_and_the_chip_is_busy_meanwhile() {
    let n = run(32768, false, true, &[]);
    let lines: Vec<&str> = n.serial.lines().collect();
    assert_eq!(lines[..2], ["first=255", "busy=2"], "{:?}", n.serial);
    let ms: u32 = lines[2].strip_prefix("ms=").unwrap().parse().unwrap();
    assert!((3..=6).contains(&ms), "{ms}");
    assert_eq!(lines[3].trim(), "255 255 255 255 100 101 102 103 104 105 106 107 108 109 255 255");
    let (mem, writes) = n.avr.eeprom(0x50).unwrap();
    assert_eq!((mem.len(), mem[4], mem[13], writes), (32768, 100, 109, 1));
}

#[test]
fn the_small_chips_page_wraps_and_what_it_held_is_there() {
    let n = run(256, false, true, &[9, 8, 7, 6, 5, 4]);
    let lines: Vec<&str> = n.serial.lines().collect();
    assert_eq!(lines[0], "first=4", "{:?}", n.serial);
    // ten bytes from 4 in a page of 8: 104.. go on at 0, and the last two over the first two
    assert_eq!(lines[3].trim(), "104 105 106 107 108 109 102 103 255 255 255 255 255 255 255 255");
}

#[test]
fn write_protect_keeps_the_bytes_and_no_supply_gives_no_answer() {
    let n = run(32768, true, true, &[]);
    assert!(n.serial.contains("busy=0\r\n") && n.serial.contains("255 255 255 255 255 255 "), "{:?}", n.serial);
    assert_eq!(n.avr.eeprom(0x50).unwrap().1, 0);
    let n = run(32768, false, false, &[]);
    assert!(n.serial.starts_with("first=-1\r\nbusy=2"), "{:?}", n.serial);
}
