// The measuring parts and the PWM of c/i2c_sensors.c with Wire alone (tests/sensors.rs runs the ELF arduino-cli makes of this: sensors.elf,
// `arduino-cli compile -b arduino:avr:nano --output-dir …`). One line for each thing asked of them.
#include <Wire.h>

const byte BME = 0x76, LIGHT = 0x23, I219 = 0x40, I226 = 0x41, TEMP = 0x48, PWM = 0x42;

void put(byte addr, byte a) {
  Wire.beginTransmission(addr);
  Wire.write(a);
  Wire.endTransmission();
}

void put(byte addr, byte a, byte b) {
  Wire.beginTransmission(addr);
  Wire.write(a);
  Wire.write(b);
  Wire.endTransmission();
}

void put16(byte addr, byte a, unsigned v) {
  Wire.beginTransmission(addr);
  Wire.write(a);
  Wire.write(v >> 8);
  Wire.write(v & 255);
  Wire.endTransmission();
}

unsigned get16(byte addr, int a) {
  if (a >= 0) put(addr, a);
  Wire.requestFrom(addr, (byte)2);
  unsigned h = Wire.read();
  return h << 8 | Wire.read();
}

byte get8(byte addr, byte a) {
  put(addr, a);
  Wire.requestFrom(addr, (byte)1);
  return Wire.read();
}

unsigned calib(byte a) {  // the calibration words come low byte first
  unsigned v = get16(BME, a);
  return v >> 8 | v << 8;
}

// the data sheet's own formulas (section 4.2.3): 0.01 degC, Pa / 256, %RH / 1024
void weather() {
  put(BME, 0xF7);
  Wire.requestFrom(BME, (byte)8);
  long b[8];
  for (byte k = 0; k < 8; k++) b[k] = Wire.read();
  long ap = b[0] << 12 | b[1] << 4 | b[2] >> 4, at = b[3] << 12 | b[4] << 4 | b[5] >> 4, ah = b[6] << 8 | b[7];
  long T1 = calib(0x88), T2 = (int)calib(0x8A), T3 = (int)calib(0x8C);
  long v1 = (((at >> 3) - (T1 << 1)) * T2) >> 11;
  long v2 = (((((at >> 4) - T1) * ((at >> 4) - T1)) >> 12) * T3) >> 14;
  long fine = v1 + v2;
  int64_t x = (int64_t)fine - 128000;
  int64_t y = x * x * (int)calib(0x98);
  y += (x * (int)calib(0x96)) << 17;
  y += (int64_t)(int)calib(0x94) << 35;
  x = ((x * x * (int)calib(0x92)) >> 8) + ((x * (int)calib(0x90)) << 12);
  x = (((((int64_t)1) << 47) + x) * calib(0x8E)) >> 33;
  int64_t p = 1048576 - ap;
  p = (((p << 31) - y) * 3125) / x;
  x = ((int64_t)(int)calib(0x9E) * (p >> 13) * (p >> 13)) >> 25;
  y = ((int64_t)(int)calib(0x9C) * p) >> 19;
  p = ((p + x + y) >> 8) + ((int64_t)(int)calib(0x9A) << 4);
  byte e4 = get8(BME, 0xE4), e5 = get8(BME, 0xE5), e6 = get8(BME, 0xE6);
  long H1 = get8(BME, 0xA1), H2 = (int)calib(0xE1), H3 = get8(BME, 0xE3), H4 = (int)((int8_t)e4 * 16 | (e5 & 15)), H5 = (int)((int8_t)e6 * 16 | e5 >> 4), H6 = (int8_t)get8(BME, 0xE7);
  long h = fine - 76800;
  h = ((((ah << 14) - (H4 << 20) - (H5 * h)) + 16384) >> 15) * (((((((h * H6) >> 10) * (((h * H3) >> 11) + 32768)) >> 10) + 2097152) * H2 + 8192) >> 14);
  h = h - (((((h >> 15) * (h >> 15)) >> 7) * H1) >> 4);
  h = constrain(h, 0, 419430400) >> 12;
  Serial.print("air ");
  Serial.print((fine * 5 + 128) >> 8);
  Serial.print(' ');
  Serial.print((long)(p >> 8));
  Serial.print(' ');
  Serial.println(h * 10 / 1024);
}

void row(const char *name, long a, long b, long c, long d) {
  Serial.print(name);
  const long all[] = { a, b, c, d };
  for (long v : all) {
    Serial.print(' ');
    Serial.print(v, HEX);
  }
  Serial.println();
}

void setup() {
  Serial.begin(115200);
  Wire.begin();
  // asleep: the reset values; then once at the highest oversampling, then all the time
  row("bme", get8(BME, 0xD0), get8(BME, 0xF7), get8(BME, 0xFD), get8(BME, 0xF4));
  put(BME, 0xF2, 5);
  put(BME, 0xF4, 0xB5);
  row("busy", get8(BME, 0xF3), get8(BME, 0xF4), 0, 0);
  delay(120);
  row("done", get8(BME, 0xF3), get8(BME, 0xF4), 0, 0);
  weather();
  // 120 ms at one lux, twice as fine, the quick one
  put(LIGHT, 0x10);
  delay(130);
  unsigned a = get16(LIGHT, -1);
  put(LIGHT, 0x11);
  delay(130);
  unsigned b = get16(LIGHT, -1);
  put(LIGHT, 0x23);
  delay(30);
  row("lux", a, b, get16(LIGHT, -1), 0);
  // 0.1 ohm, 0.1 mA a step
  unsigned cfg = get16(I219, 0);
  put16(I219, 5, 4096);
  delay(3);
  row("i219", cfg, get16(I219, 1), get16(I219, 2), get16(I219, 5));
  a = get16(I219, 4);
  b = get16(I219, 3);
  row("amps", a, b, get16(I219, 2) & 2, 0);
  put16(I219, 0, 0x019F);  // 16 V and 40 mV
  delay(3);
  row("low", get16(I219, 1), get16(I219, 2), 0, 0);
  row("i226", get16(I226, 0xFE), get16(I226, 0xFF), get16(I226, 0), 0);
  put16(I226, 5, 512);  // 0.1 ohm, 0.1 mA a step
  put16(I226, 7, 8000);  // 20 mV over the shunt pulls ALERT
  put16(I226, 6, 0x8000);
  delay(5);
  row("226", get16(I226, 1), get16(I226, 2), get16(I226, 4), get16(I226, 3));
  row("flag", get16(I226, 6), get16(I226, 6) & 8, 0, 0);
  row("t", get16(TEMP, 0), get16(TEMP, 3), get16(TEMP, 2), get8(TEMP, 1));
  put16(TEMP, 2, 20 << 8);
  put16(TEMP, 3, 24 << 8);
  // 50 Hz only takes while asleep
  put(PWM, 0xFE, 121);
  put(PWM, 0, 0x10);
  put(PWM, 0xFE, 121);
  put(PWM, 0, 0x20);
  Wire.beginTransmission(PWM);
  const byte two[] = { 6, 0, 0, 0x33, 1, 0, 0x10, 0, 0 };  // LED0 307/4096, LED1 on
  Wire.write(two, sizeof two);
  Wire.endTransmission();
  row("pwm", get8(PWM, 0xFE), get8(PWM, 0), get8(PWM, 8), get8(PWM, 9));
  Serial.println("end");
}

void loop() {}
