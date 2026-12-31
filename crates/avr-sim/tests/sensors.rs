//! The measuring parts and the PWM on the Nano's I2C bus (c/i2c_sensors.c) read and written by a sketch with Wire alone
//! (tests/firmware/sensors.ino → sensors.elf, built by arduino-cli).

use avr_sim::{Board, Chip, NANO, read_elf};

#[test]
fn the_sensors_and_the_pwm_answer_a_sketch() {
    let mut n = Board::new(&NANO, &read_elf(include_bytes!("firmware/sensors.elf")).unwrap()).unwrap();
    // what each measures: 23.5 deg C, 45 %, 1013.25 hPa; 100 lx; 50 mV over the shunt of a 12 V bus; 30 mV of 5 V; 24.6 deg C
    let world: [(Chip, u8, &[f64]); 6] = [
        (Chip::Bme280, 0x76, &[23.5, 45.0, 101_325.0]),
        (Chip::Bh1750, 0x23, &[100.0]),
        (Chip::Ina219, 0x40, &[0.05, 12.0]),
        (Chip::Ina226, 0x41, &[0.03, 5.0]),
        (Chip::Lm75, 0x48, &[24.6]),
        (Chip::Pca9685, 0x42, &[]),
    ];
    for (k, a, _) in world {
        assert!(n.avr.add_chip(k, a, &[]));
    }
    let mut alert = [None, None];
    for k in 1..=1100 {
        let t = k as f64 * 1e-3;
        for (_, a, v) in world {
            n.avr.set_chip(a, true, true, v);
        }
        n.advance(t, |_| 5.0);
        for (w, a) in alert.iter_mut().zip([0x41, 0x48]) {
            if n.avr.chip_out(a).unwrap()[0] == 1.0 {
                w.get_or_insert(t);
            }
        }
    }
    assert!(n.avr.stopped().is_none());
    let want = [
        "bme 60 80 80 0",
        "busy 8 B5 0 0",
        "done 0 B4 0 0",
        // (the sketch cuts the pascals short)
        "air 2350 101324 450",
        "lux 78 F0 78 0",
        // 5000 steps of 10 uV; 12 V is 3000 steps of 4 mV, with "ready"; 500 mA; 6 W in steps of 2 mW
        "i219 399F 1388 5DC2 1000",
        "amps 1388 BB8 2 0",
        // 40 mV at most in this range
        "low FA0 5DC2 0 0",
        "i226 5449 2260 4127 0",
        // 12000 steps of 2.5 uV; 4000 of 1.25 mV; 300 mA; 1.5 W in steps of 2.5 mW
        "226 2EE0 FA0 BB8 258",
        // (the arguments are read from the last: "ready" is there once, then read away)
        "flag 8010 8 0 0",
        // 24.5 deg C, 80 and 75
        "t 1880 5000 4B00 0",
        "pwm 79 20 33 1",
        "end",
    ];
    assert_eq!(n.serial.lines().map(str::trim).collect::<Vec<_>>(), want);
    // both alerts: the INA226's at once, the thermostat's after its limit was put under the room's temperature
    assert!(alert[0].is_some() && alert[1].is_some_and(|t| t > alert[0].unwrap()), "{alert:?}");
    let out = n.avr.chip_out(0x42).unwrap();
    assert_eq!(out[..3], [307.0 / 4096.0, 1.0, 0.0]);
    assert!((out[16] - 50.0).abs() < 0.1 && out[17] == 1.0, "{out:?}");
}
