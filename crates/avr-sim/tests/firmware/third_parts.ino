// The parts added on 2026-12-31 in the third batch (ADS1015, TMP117, MCP9808, MCP23008, BMP280, VEML7700 on I2C, MCP3202 and MCP4131 on
// SPI), each spoken to by its data sheet with the core's own functions (tests/third_parts.rs runs the ELF arduino-cli makes of this:
// third_parts.elf, `arduino-cli compile -b arduino:avr:nano --output-dir ...`).
#include <SPI.h>
#include <Wire.h>

const byte ADC2 = 10, POT = 9;

void row(const char *name, long a, long b, long c, long d) {
  const long all[] = { a, b, c, d };
  Serial.print(name);
  for (long v : all) {
    Serial.print(' ');
    Serial.print(v);
  }
  Serial.println();
}

void ask(byte addr, byte reg, byte n) {
  Wire.beginTransmission(addr);
  Wire.write(reg);
  Wire.endTransmission(false);
  Wire.requestFrom(addr, n);
}

unsigned get2(byte addr, byte reg) {
  ask(addr, reg, 2);
  unsigned v = Wire.read() << 8;
  return v | Wire.read();
}

unsigned low2(byte addr, byte reg) {
  ask(addr, reg, 2);
  unsigned v = Wire.read();
  return v | (unsigned)Wire.read() << 8;
}

byte get1(byte addr, byte reg) {
  ask(addr, reg, 1);
  return Wire.read();
}

void set1(byte addr, byte reg, byte v) {
  Wire.beginTransmission(addr);
  Wire.write(reg);
  Wire.write(v);
  Wire.endTransmission();
}

void set2(byte addr, byte reg, byte first, byte second) {
  Wire.beginTransmission(addr);
  Wire.write(reg);
  Wire.write(first);
  Wire.write(second);
  Wire.endTransmission();
}

int adc(byte sgl, byte odd) {
  digitalWrite(ADC2, LOW);
  SPI.transfer(1);
  int v = (SPI.transfer(sgl << 7 | odd << 6 | 0x20) & 15) << 8;
  v |= SPI.transfer(0);
  digitalWrite(ADC2, HIGH);
  return v;
}

void pot(byte n, byte a, byte b) {
  digitalWrite(POT, LOW);
  SPI.transfer(a);
  if (n > 1) SPI.transfer(b);
  digitalWrite(POT, HIGH);
  delay(20);
}

// the data sheet's formulas, in floating point
void bmp() {
  int32_t d[12];
  ask(0x76, 0x88, 24);
  for (byte k = 0; k < 12; k++) {
    unsigned v = Wire.read();
    v |= (unsigned)Wire.read() << 8;
    d[k] = k == 0 || k == 3 ? (int32_t)v : (int32_t)(int)v;
  }
  set1(0x76, 0xF4, 0x25);  // both once each, once
  delay(12);
  ask(0x76, 0xF7, 6);
  int32_t raw[2];
  for (byte k = 0; k < 2; k++) {
    raw[k] = (int32_t)Wire.read() << 12;
    raw[k] |= (int32_t)Wire.read() << 4;
    raw[k] |= Wire.read() >> 4;
  }
  float v1 = (raw[1] / 16384.0 - d[0] / 1024.0) * d[1], v2 = raw[1] / 131072.0 - d[0] / 8192.0;
  float fine = v1 + v2 * v2 * d[2];
  v1 = fine / 2 - 64000;
  v2 = v1 * v1 * d[8] / 32768 + v1 * d[7] * 2;
  v2 = v2 / 4 + d[6] * 65536.0;
  v1 = (d[5] * v1 * v1 / 524288 + d[4] * v1) / 524288;
  v1 = (1 + v1 / 32768) * d[3];
  float p = (1048576.0 - raw[0] - v2 / 4096) * 6250 / v1;
  p += (d[11] * p * p / 2147483648.0 + p * d[10] / 32768 + d[9]) / 16;
  row("bmp", get1(0x76, 0xD0), lround(fine / 51.2), lround(p / 10), get1(0x76, 0xF4) & 3);
}

void setup() {
  Serial.begin(115200);
  digitalWrite(ADC2, HIGH);
  digitalWrite(POT, HIGH);
  pinMode(ADC2, OUTPUT);
  pinMode(POT, OUTPUT);
  SPI.begin();
  Wire.begin();
  row("adc2", adc(1, 0), adc(1, 1), adc(0, 0), adc(0, 1));
  delay(20);
  pot(2, 0x00, 32);  // a quarter
  pot(1, 0x04, 0);   // one up
  pot(1, 0x08, 0);   // and down again
  pot(1, 0x08, 0);
  pot(2, 0x01, 0x00);  // all the way
  pot(1, 0x04, 0);     // no further
  pot(2, 0x40, 0xf7);  // shut down
  // the ADC: 1.25 V in +-4.096 V, once, in 3300 a second: 625 of its 2 mV steps, at the top of sixteen bits
  set2(0x48, 1, 0xC3, 0xE3);
  unsigned busy = get2(0x48, 1) >> 15;
  delay(2);
  row("ads", busy, get2(0x48, 1) >> 15, get2(0x48, 0) >> 4, get2(0x48, 0) & 15);
  // the thermometers: 25.07 deg C
  delay(300);
  row("tmp", get2(0x49, 15), get2(0x49, 0), get2(0x49, 1), get2(0x49, 1));
  set2(0x49, 2, 24 * 128 >> 8, 0);
  set2(0x49, 1, 0x0C, 0x00);  // once, not averaged
  unsigned c = get2(0x49, 1);
  delay(18);
  row("once", c, get2(0x49, 1), get2(0x49, 1), get2(0x49, 2));
  row("nine", get2(0x18, 6), get2(0x18, 7), get2(0x18, 5), get1(0x18, 8));
  set2(0x18, 2, 24 >> 4, 24 << 4 & 0xff);
  set2(0x18, 4, 80 >> 4, 0);
  set2(0x18, 1, 0, 8);  // the alert as a comparator
  set1(0x18, 8, 0);     // half degrees
  delay(300);
  row("half", get2(0x18, 5), get2(0x18, 1), get2(0x18, 2), get1(0x18, 8));
  // the port: GP0 to GP3 out, the others in, with GP7 pulled up and turned round
  set1(0x20, 0, 0xF0);
  set1(0x20, 9, 0x05);
  set1(0x20, 6, 0x80);
  set1(0x20, 1, 0x80);
  set1(0x20, 2, 0x10);
  delay(5);
  row("port", get1(0x20, 9), get1(0x20, 10), get1(0x20, 0), get1(0x20, 6));
  // the light: off until it is told; at a gain of 1 in 100 ms, then of an eighth in 25 ms
  delay(120);
  unsigned dark = low2(0x10, 4);
  set2(0x10, 0, 0, 0);
  delay(110);
  unsigned one = low2(0x10, 4);
  set2(0x10, 0, 0x00, 0x13);
  delay(35);
  row("light", dark, one, low2(0x10, 4), low2(0x10, 7));
  bmp();
  Serial.println("end");
}

void loop() {}
