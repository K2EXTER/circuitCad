// The parts added to c/pin_parts.c and c/i2c_sensors.c on 2026-12-31 (MCP3208, MCP3204, MCP4922, TMP102, MCP3421), each spoken to by its
// data sheet with the core's own functions (tests/more_parts.rs runs the ELF arduino-cli makes of this: more_parts.elf,
// `arduino-cli compile -b arduino:avr:nano --output-dir ...`).
#include <SPI.h>
#include <Wire.h>

const byte ADC8 = 10, ADC4 = 9, DAC = 8, LDAC = 7;

void row(const char *name, long a, long b, long c, long d) {
  const long all[] = { a, b, c, d };
  Serial.print(name);
  for (long v : all) {
    Serial.print(' ');
    Serial.print(v);
  }
  Serial.println();
}

// `single`: one channel, or the pair it begins
int adc(byte cs, bool single, byte ch) {
  digitalWrite(cs, LOW);
  SPI.transfer(0x04 | single << 1 | ch >> 2);
  int v = (SPI.transfer(ch << 6) & 15) << 8;
  v |= SPI.transfer(0);
  digitalWrite(cs, HIGH);
  return v;
}

void dac(word w, byte bytes) {
  digitalWrite(DAC, LOW);
  SPI.transfer(w >> 8);
  if (bytes > 1) SPI.transfer(w);
  if (bytes > 2) SPI.transfer(0xff);
  digitalWrite(DAC, HIGH);
}

int word2(byte addr, byte reg) {
  Wire.beginTransmission(addr);
  Wire.write(reg);
  Wire.endTransmission();
  Wire.requestFrom(addr, (byte)2);
  int v = Wire.read() << 8;
  return v | Wire.read();
}

void set2(byte addr, byte reg, word v) {
  Wire.beginTransmission(addr);
  Wire.write(reg);
  Wire.write(v >> 8);
  Wire.write(v);
  Wire.endTransmission();
}

void ask(byte config) {
  Wire.beginTransmission(0x68);
  Wire.write(config);
  Wire.endTransmission();
}

// the result (sign and all) and the configuration behind it
long delta(byte n, byte &config) {
  Wire.requestFrom((byte)0x68, (byte)(n + 1));
  long v = (int8_t)Wire.read();
  while (--n) v = v << 8 | Wire.read();
  config = Wire.read();
  return v;
}

void setup() {
  Serial.begin(115200);
  const byte outs[] = { ADC8, ADC4, DAC, LDAC };
  for (byte p : outs) {
    digitalWrite(p, HIGH);
    pinMode(p, OUTPUT);
  }
  SPI.begin();
  Wire.begin();
  row("adc8", adc(ADC8, true, 0), adc(ADC8, true, 5), adc(ADC8, true, 7), adc(ADC8, false, 0));
  row("adc4", adc(ADC4, true, 1), adc(ADC4, true, 3), adc(ADC4, false, 2), adc(ADC4, false, 3));
  // A half of its reference, B a quarter, twice; out only as LDAC falls (at 100 ms). Then a word cut short, and one too long
  dac(0x3000 | 2048, 2);
  dac(0x9000 | 1024, 2);
  delay(100 - millis());
  digitalWrite(LDAC, LOW);
  delay(100);
  dac(0x3fff, 1);
  dac(0xb000 | 4095, 3);
  // the thermometer: 25.0625 deg C, below nothing in the thirteen bits; the limits
  row("tmp", word2(0x48, 0), word2(0x48, 1) & 0xffff, word2(0x48, 2), word2(0x48, 3));
  set2(0x48, 1, 0x60b0);
  set2(0x48, 3, 24 * 128);
  set2(0x48, 2, 20 * 128);
  delay(300);
  row("wide", word2(0x48, 0), word2(0x48, 1) & 0xffff, 0, 0);
  // shut down, and once
  set2(0x48, 1, 0x61a0);
  delay(20);
  int off = word2(0x48, 1) >> 15 & 1;
  set2(0x48, 1, 0xe1a0);
  int during = word2(0x48, 1) >> 15 & 1;
  delay(15);
  row("once", off, during, word2(0x48, 1) >> 15 & 1, word2(0x48, 0));
  // the ADC of eighteen bits: 12.5 mV. Twelve bits all the time, then eighteen with a gain of eight, once
  byte c, d;
  long v = delta(2, c);
  delta(2, d);
  row("delta", v, c, d, 0);
  ask(0x8f);
  delay(100);
  v = delta(3, c);
  delay(200);
  long w = delta(3, d);
  row("fine", v, c, w, d);
  Serial.println("end");
}

void loop() {}
