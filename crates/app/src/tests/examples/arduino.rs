//! The samples of the Arduino boards, the ATtiny85 and the Pico 2, with their sketches.

use super::*;

/// The sketch of the Arduino pot sample: the knob on A0 sets the LED on D9 (analogWrite), and the reading goes to the serial monitor.
pub const ARDUINO_POT_SKETCH: &str = "// A0 につないだボリュームを読んで、D9 の LED の明るさにします
void setup() {
  Serial.begin(9600);
  pinMode(9, OUTPUT);
}

void loop() {
  int v = analogRead(A0);   // 0〜1023
  analogWrite(9, v / 4);    // 0〜255
  Serial.println(v);
  delay(200);
}
";

/// The sketch of the Mega sample: a light running along the LEDs on D22, D24, D26, D28, its pace set by the knob on A8.
const ARDUINO_MEGA_SKETCH: &str = "// D22・D24・D26・D28 の LED を順に点ける流れる光。A8 のボリュームで速さが変わります
void setup() {
  Serial.begin(9600);
  for (int k = 0; k < 4; k++) {
    pinMode(22 + 2 * k, OUTPUT);
  }
}

void loop() {
  for (int k = 0; k < 4; k++) {
    int wait = map(analogRead(A8), 0, 1023, 50, 500);
    digitalWrite(22 + 2 * k, HIGH);
    delay(wait);
    digitalWrite(22 + 2 * k, LOW);
  }
  Serial.println(analogRead(A8));
}
";

/// The Arduino Mega sample (W5 ③): four LEDs (330 ohm each) on D22, D24, D26, D28 and a potentiometer on A8, a light running
/// along them. The Mega stays beside the breadboard, wired to it. `cargo test -p app write_arduino_mega_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_mega_example() {
    let root = examples_dir();
    let mega = library_part("ARDUINO_MEGA");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(mega.symbol(), &mega.default_value(), &mega.footprint_name(), (20, 0), 0);
    let number = |name: &str| mega.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    // a label out to the side of the pin (label_pin goes up or down from a pin far from the middle, through its neighbours)
    let label_pin = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap();
        let end = (pt.0 + 3 * (pt.0 - s.components[idx].pos.0).signum(), pt.1);
        s.wires.push(sch_core::Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    label_pin(&mut s, u, &number("GND"), "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    for k in 0..4 {
        let (pin, out, a) = (format!("D{}", 22 + 2 * k), format!("L{k}"), format!("A{k}"));
        label_pin(&mut s, u, &number(&pin), &out);
        let r = s.add(Kind::Resistor, (90, -30 + 20 * k), 1);
        s.components[r].value = "330".into();
        super::label_pin(&mut s, r, "1", &out);
        super::label_pin(&mut s, r, "2", &a);
        let d = s.add(Kind::Led, (110, -30 + 20 * k), 1);
        super::label_pin(&mut s, d, "A", &a);
        super::label_pin(&mut s, d, "K", "GND");
    }
    let vr = s.add(Kind::Pot, (-30, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    super::label_pin(&mut s, vr, "1", "5V");
    super::label_pin(&mut s, vr, "2", "KNOB");
    super::label_pin(&mut s, vr, "3", "GND");
    label_pin(&mut s, u, &number("A8"), "KNOB");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), ARDUINO_MEGA_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_mega.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketch of the Uno sample: the LEDs on D3, D5, D6 (PWM pins) brighten and dim in turn, the pace set by the knob on A0.
const ARDUINO_UNO_SKETCH: &str = "// D3・D5・D6 の LED を順に、だんだん明るく・暗くします (analogWrite)。A0 のボリュームで速さが変わります
const int leds[3] = {3, 5, 6};

void setup() {
  Serial.begin(9600);
  for (int k = 0; k < 3; k++) {
    pinMode(leds[k], OUTPUT);
  }
}

void loop() {
  for (int k = 0; k < 3; k++) {
    int wait = map(analogRead(A0), 0, 1023, 2, 20);
    for (int b = 0; b <= 255; b += 15) {
      analogWrite(leds[k], b);
      delay(wait);
    }
    for (int b = 255; b >= 0; b -= 15) {
      analogWrite(leds[k], b);
      delay(wait);
    }
  }
  Serial.println(analogRead(A0));
}
";

/// The Arduino Uno sample: three LEDs (330 ohm each) on D3, D5, D6 fading in turn, their pace set by the potentiometer on A0.
/// The Uno stays beside the breadboard, wired to it like the Mega. `cargo test -p app write_arduino_uno_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_uno_example() {
    let root = examples_dir();
    let uno = library_part("ARDUINO_UNO");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(uno.symbol(), &uno.default_value(), &uno.footprint_name(), (20, 0), 0);
    let number = |name: &str| uno.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    let label_pin = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap();
        let end = (pt.0 + 3 * (pt.0 - s.components[idx].pos.0).signum(), pt.1);
        s.wires.push(sch_core::Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    label_pin(&mut s, u, &number("GND"), "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    for (k, pin) in ["D3", "D5", "D6"].into_iter().enumerate() {
        let (out, a) = (format!("L{k}"), format!("A{k}"));
        label_pin(&mut s, u, &number(pin), &out);
        let r = s.add(Kind::Resistor, (90, -20 + 20 * k as i32), 1);
        s.components[r].value = "330".into();
        super::label_pin(&mut s, r, "1", &out);
        super::label_pin(&mut s, r, "2", &a);
        let d = s.add(Kind::Led, (110, -20 + 20 * k as i32), 1);
        super::label_pin(&mut s, d, "A", &a);
        super::label_pin(&mut s, d, "K", "GND");
    }
    let vr = s.add(Kind::Pot, (-30, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    super::label_pin(&mut s, vr, "1", "5V");
    super::label_pin(&mut s, vr, "2", "KNOB");
    super::label_pin(&mut s, vr, "3", "GND");
    label_pin(&mut s, u, &number("A0"), "KNOB");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), ARDUINO_UNO_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_uno.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketch of the SHT31 sample: the temperature and humidity read over I2C every second, the LED on D13 lit from 28 degrees.
pub const ARDUINO_SHT31_SKETCH: &str = "// SHT31 (I2C、アドレス 0x44) で温度と湿度を測って、シリアルモニタに出します。
// 28 ℃ 以上で D13 の LED を点けます (ファンを回す代わり)。試作のタブの「周りの温度」「周りの湿度」で変わります
#include <Wire.h>

const byte SHT = 0x44;

// センサーが付けてくる CRC (データが壊れていないかの印) を計算します
byte crc8(const byte *d, byte n) {
  byte crc = 0xFF;
  for (byte i = 0; i < n; i++) {
    crc ^= d[i];
    for (byte b = 0; b < 8; b++) crc = (crc & 0x80) ? (crc << 1) ^ 0x31 : crc << 1;
  }
  return crc;
}

// 1 回測ります。センサーが応答しないか、データが壊れていたら false
bool readSht(float &t, float &rh) {
  Wire.beginTransmission(SHT);
  Wire.write(0x24);  // 測定のコマンド 0x2400 (繰り返し精度 高)
  Wire.write(0x00);
  if (Wire.endTransmission() != 0) return false;
  delay(15);         // 測り終わるまで待つ
  if (Wire.requestFrom(SHT, (byte)6) != 6) return false;
  byte d[6];
  for (byte i = 0; i < 6; i++) d[i] = Wire.read();
  if (crc8(d, 2) != d[2] || crc8(d + 3, 2) != d[5]) return false;
  t = -45 + 175.0 * ((word)d[0] << 8 | d[1]) / 65535.0;
  rh = 100.0 * ((word)d[3] << 8 | d[4]) / 65535.0;
  return true;
}

void setup() {
  Serial.begin(9600);
  Wire.begin();
  pinMode(13, OUTPUT);
}

void loop() {
  float t, rh;
  if (readSht(t, rh)) {
    Serial.print(\"t=\");
    Serial.print(t, 1);
    Serial.print(\" C  rh=\");
    Serial.print(rh, 1);
    Serial.println(\" %\");
    digitalWrite(13, t >= 28 ? HIGH : LOW);
  } else {
    Serial.println(\"no answer from SHT31 (wiring, supply, pull-ups?)\");
  }
  delay(1000);
}
";

/// The sketch of the servo sample: the knob on A0 sets the servo's angle on D9 (Arduino's Servo library).
pub const ARDUINO_SERVO_SKETCH: &str = "// A0 のボリュームを回すと、D9 のサーボが同じだけ回ります (Servo ライブラリ)
#include <Servo.h>

Servo servo;

void setup() {
  Serial.begin(9600);
  servo.attach(9);
}

void loop() {
  int angle = map(analogRead(A0), 0, 1023, 0, 180);
  servo.write(angle);   // 0〜180 度
  Serial.println(angle);
  delay(100);
}
";

/// The servo sample (W5 ⑤): a micro servo on the Nano's D9 (powered from its 5 V), a potentiometer on A0 setting its angle,
/// run as the real chip's instructions (the Servo library). `cargo test -p app write_arduino_servo_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_servo_example() {
    let root = examples_dir();
    let nano = library_part("ARDUINO_NANO");
    let servo = library_part("MICRO_SERVO");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
    let number = |name: &str| nano.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    label_pin(&mut s, u, &number("D9"), "SIG");
    label_pin(&mut s, u, &number("A0"), "KNOB");
    label_pin(&mut s, u, "4", "GND");
    label_pin(&mut s, u, "29", "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    let m = s.add_custom(servo.symbol(), &servo.default_value(), &servo.footprint_name(), (70, 0), 0);
    label_pin(&mut s, m, "1", "GND");
    label_pin(&mut s, m, "2", "5V");
    label_pin(&mut s, m, "3", "SIG");
    let vr = s.add(Kind::Pot, (-20, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let refdes = s.components[u].refdes.clone();
    let settings = crate::schematic::SheetSettings {
        sketches: [(refdes.clone(), ARDUINO_SERVO_SKETCH.to_string())].into_iter().collect(),
        sketch_real: [refdes].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_servo.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The sketch of the ATtiny85 sample: the LED on PB1 blinks, the knob on A1 (PB2) sets how fast.
pub const ATTINY85_SKETCH: &str = "// ATtiny85 の PB1 の LED を点滅させます。A1 (PB2) のボリュームで速さが変わります
// ATtiny85 には USB が無いので、8 番 (VCC) と 4 番 (GND) に電源をつなぎます
void setup() {
  pinMode(1, OUTPUT);
}

void loop() {
  int wait = map(analogRead(A1), 0, 1023, 50, 500);
  digitalWrite(1, HIGH);
  delay(wait);
  digitalWrite(1, LOW);
  delay(wait);
}
";

/// The ATtiny85 sample (W5 ③): an ATtiny85 (DIP-8) on a 5 V bench supply, an LED on PB1 (330 ohm) blinking at the pace a
/// potentiometer on A1 (PB2) sets. `cargo test -p app write_attiny85_example -- --ignored`
#[test]
#[ignore]
fn write_attiny85_example() {
    let root = examples_dir();
    let tiny = library_part("ATTINY85-20PU");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (-40, 0), 0);
    s.components[v1].value = "5".into();
    label_pin(&mut s, v1, "+", "5V");
    label_pin(&mut s, v1, "-", "GND");
    let u = s.add_custom(tiny.symbol(), &tiny.default_value(), &tiny.footprint_name(), (20, 0), 0);
    // pins: 8 VCC, 4 GND, 6 PB1, 7 PB2
    label_pin(&mut s, u, "8", "5V");
    label_pin(&mut s, u, "4", "GND");
    label_pin(&mut s, u, "6", "OUT");
    label_pin(&mut s, u, "7", "KNOB");
    let r = s.add(Kind::Resistor, (60, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (60, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let vr = s.add(Kind::Pot, (-10, 30), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "5V");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    let c = s.add(Kind::Capacitor, (0, -30), 1);
    s.components[c].value = "100n".into();
    label_pin(&mut s, c, "1", "5V");
    label_pin(&mut s, c, "2", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), ATTINY85_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("attiny85_blink.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The SHT31 sample (W5 ⑤): an SHT31 module on the Nano's I2C bus (SDA A4, SCL A5, powered from its 5 V; the module's own
/// pull-ups), read by the real chip's instructions; an LED on D13 (330 ohm) lit from 28 degrees.
/// `cargo test -p app write_arduino_sht31_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_sht31_example() {
    let root = examples_dir();
    let nano = library_part("ARDUINO_NANO");
    let sht = library_part("SHT31_MODULE");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
    let number = |name: &str| nano.pins.iter().find(|p| p.name == name).map(|p| p.number.clone()).unwrap();
    label_pin(&mut s, u, &number("D13"), "OUT");
    label_pin(&mut s, u, "4", "GND");
    label_pin(&mut s, u, "29", "GND");
    label_pin(&mut s, u, &number("5V"), "5V");
    label_pin(&mut s, u, &number("A4"), "SDA");
    label_pin(&mut s, u, &number("A5"), "SCL");
    let r = s.add(Kind::Resistor, (60, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (60, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let m = s.add_custom(sht.symbol(), &sht.default_value(), &sht.footprint_name(), (-30, 0), 0);
    label_pin(&mut s, m, "1", "5V");
    label_pin(&mut s, m, "2", "GND");
    label_pin(&mut s, m, "3", "SCL");
    label_pin(&mut s, m, "4", "SDA");
    let mut v = serde_json::to_value(&s).unwrap();
    let refdes = s.components[u].refdes.clone();
    let settings = crate::schematic::SheetSettings {
        sketches: [(refdes.clone(), ARDUINO_SHT31_SKETCH.to_string())].into_iter().collect(),
        sketch_real: [refdes].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_sht31.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The Arduino samples (B6 ⑤): an Arduino Nano blinking an LED on D13 (through 330 ohm), and one reading a potentiometer on A0 to
/// set an LED on D9. The Nano gives the 5 V from USB. `cargo test -p app write_arduino_examples -- --ignored`
#[test]
#[ignore]
fn write_arduino_examples() {
    let root = examples_dir();
    for (file, pot) in [("arduino_blink", false), ("arduino_pot", true)] {
        let nano = library_part("ARDUINO_NANO");
        let mut s = sch_core::Schematic::default();
        let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
        // pins: 16 D13, 12 D9, 19 A0, 27 5V, 4 and 29 GND
        let out = if pot { "12" } else { "16" };
        label_pin(&mut s, u, out, "OUT");
        label_pin(&mut s, u, "4", "GND");
        label_pin(&mut s, u, "29", "GND");
        label_pin(&mut s, u, "27", "5V");
        let r = s.add(Kind::Resistor, (60, -10), 1);
        s.components[r].value = "330".into();
        label_pin(&mut s, r, "1", "OUT");
        label_pin(&mut s, r, "2", "LEDA");
        let d = s.add(Kind::Led, (60, 10), 1);
        label_pin(&mut s, d, "A", "LEDA");
        label_pin(&mut s, d, "K", "GND");
        let sketch = if pot {
            let vr = s.add(Kind::Pot, (-20, 0), 1);
            s.components[vr].value = "10k POS=30".into();
            label_pin(&mut s, vr, "1", "5V");
            label_pin(&mut s, vr, "2", "KNOB");
            label_pin(&mut s, vr, "3", "GND");
            label_pin(&mut s, u, "19", "KNOB");
            ARDUINO_POT_SKETCH
        } else {
            // the same sketch as a folder arduino-cli builds (W4, "ピンとファーム…" → "ビルドと書き込み"); the port is the user's
            let dir = root.join("firmware/blink");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("blink.ino"), crate::breadboard::BLINK).unwrap();
            s.firmware = sch_core::firmware::FirmwareBuild { toolchain: "arduino".into(), folder: "firmware/blink".into(), board: "arduino:avr:nano".into(), ..Default::default() };
            crate::breadboard::BLINK
        };
        let mut v = serde_json::to_value(&s).unwrap();
        let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), sketch.to_string())].into_iter().collect(), ..Default::default() };
        crate::schematic::with_settings(&mut v, &settings);
        std::fs::write(root.join(format!("{file}.schjson")), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    }
}

/// The sketch of the Pico 2 sample: the LED on GP15 blinks, its pace set by the knob on A0 (GP26), and the pace goes to the serial
/// monitor.
const PICO2_BLINK_SKETCH: &str = "// Raspberry Pi Pico 2: blink the LED on GP15; the knob on A0 (GP26) sets the pace
void setup() {
  pinMode(15, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  int wait = map(analogRead(A0), 0, 1023, 100, 1000);
  Serial.println(wait);
  digitalWrite(15, HIGH);
  delay(wait);
  digitalWrite(15, LOW);
  delay(wait);
}
";

/// The Raspberry Pi Pico 2 sample: an LED (330 ohm) on GP15 and a potentiometer from 3V3 on A0 (GP26); the pins are 3.3 V.
/// `cargo test -p app write_pico2_example -- --ignored`
#[test]
#[ignore]
fn write_pico2_example() {
    let root = examples_dir();
    let pico = library_part("PICO2");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(pico.symbol(), &pico.default_value(), &pico.footprint_name(), (20, 0), 0);
    // pins: 20 GP15, 31 GP26/A0, 36 3V3, 3 and 38 GND
    label_pin(&mut s, u, "20", "OUT");
    label_pin(&mut s, u, "3", "GND");
    label_pin(&mut s, u, "38", "GND");
    label_pin(&mut s, u, "36", "3V3");
    label_pin(&mut s, u, "31", "KNOB");
    let r = s.add(Kind::Resistor, (70, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (70, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let vr = s.add(Kind::Pot, (-30, 0), 1);
    s.components[vr].value = "10k POS=30".into();
    label_pin(&mut s, vr, "1", "3V3");
    label_pin(&mut s, vr, "2", "KNOB");
    label_pin(&mut s, vr, "3", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { sketches: [(s.components[u].refdes.clone(), PICO2_BLINK_SKETCH.to_string())].into_iter().collect(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("pico2_blink.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The blocks of the Arduino blocks sample: the button on D2 (to ground, the pin pulled up inside) lights the LED on D13 while it
/// is held, and each press is counted and sent to the serial monitor.
fn arduino_blocks_sketch() -> String {
    use sim_core::sketch::blocks::{BExpr, Block, BlockSketch, PinMode, VarDecl};
    let pressed = || BExpr::Bin("==".into(), Box::new(BExpr::DigitalRead(Box::new(BExpr::Int(2)))), Box::new(BExpr::Name("LOW".into())));
    let led = || BExpr::Name("LED_BUILTIN".into());
    let s = BlockSketch {
        vars: vec![VarDecl { name: "presses".into(), float: false, init: BExpr::Int(0) }],
        setup: vec![
            Block::PinMode { pin: led(), mode: PinMode::Output },
            Block::PinMode { pin: BExpr::Int(2), mode: PinMode::InputPullup },
            Block::SerialBegin(BExpr::Int(9600)),
        ],
        looped: vec![
            Block::If {
                cond: pressed(),
                then: vec![
                    Block::DigitalWrite { pin: led(), value: BExpr::Name("HIGH".into()) },
                    Block::Change { name: "presses".into(), by: BExpr::Int(1) },
                    Block::Print { value: BExpr::Text("presses: ".into()), newline: false },
                    Block::Print { value: BExpr::Name("presses".into()), newline: true },
                    // wait for the button to be let go (one press is counted once)
                    Block::While { cond: pressed(), body: vec![Block::Delay(BExpr::Int(10))] },
                ],
                els: Some(vec![Block::DigitalWrite { pin: led(), value: BExpr::Name("LOW".into()) }]),
            },
            Block::Delay(BExpr::Int(20)),
        ],
    };
    // without the "made from blocks" comment line: the sample reads the same in either language (the app writes that line,
    // in the UI's language, when the blocks are first changed)
    let code = sim_core::sketch::blocks::to_code(&s);
    code.strip_prefix(sim_core::sketch::blocks::HEADER).unwrap_or(&code).trim_start_matches('\n').to_string()
}

/// The Arduino blocks sample (B6): an Arduino Nano with a push button from D2 to ground and an LED (330 ohm) on D13, its sketch
/// written as blocks. `cargo test -p app write_arduino_blocks_example -- --ignored`
#[test]
#[ignore]
fn write_arduino_blocks_example() {
    let root = examples_dir();
    let nano = library_part("ARDUINO_NANO");
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(nano.symbol(), &nano.default_value(), &nano.footprint_name(), (20, 0), 0);
    // pins: 5 D2, 16 D13, 4 and 29 GND (named sideways: D2 is near the top, where a label going up would cross its neighbours)
    side_label(&mut s, u, "5", "BTN");
    side_label(&mut s, u, "16", "OUT");
    side_label(&mut s, u, "4", "GND");
    side_label(&mut s, u, "29", "GND");
    let sw_part = library_part("SW_PUSH");
    let sw = s.add_custom(sw_part.symbol(), &sw_part.default_value(), &sw_part.footprint_name(), (-30, 20), 0);
    label_pin(&mut s, sw, "1", "BTN");
    label_pin(&mut s, sw, "2", "GND");
    let r = s.add(Kind::Resistor, (60, -10), 1);
    s.components[r].value = "330".into();
    label_pin(&mut s, r, "1", "OUT");
    label_pin(&mut s, r, "2", "LEDA");
    let d = s.add(Kind::Led, (60, 10), 1);
    label_pin(&mut s, d, "A", "LEDA");
    label_pin(&mut s, d, "K", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let refdes = s.components[u].refdes.clone();
    let settings = crate::schematic::SheetSettings {
        sketches: [(refdes.clone(), arduino_blocks_sketch())].into_iter().collect(),
        sketch_blocks: [refdes].into_iter().collect(),
        ..Default::default()
    };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("arduino_blocks.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
