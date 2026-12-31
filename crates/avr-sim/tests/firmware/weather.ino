// 温度・湿度・気圧 (BME280、アドレス 0x76) と明るさ (BH1750、0x23) を、1 秒ごとにシリアルモニタへ出します。
// BME280 は生の数を出すので、部品ごとに違う補正の係数を中から読み、データシートの式で直します
#include <Wire.h>

const byte BME = 0x76, LIGHT = 0x23;

void writeReg(byte reg, byte value) {
  Wire.beginTransmission(BME);
  Wire.write(reg);
  Wire.write(value);
  Wire.endTransmission();
}

void readRegs(byte reg, byte *to, byte n) {
  Wire.beginTransmission(BME);
  Wire.write(reg);
  Wire.endTransmission();
  Wire.requestFrom(BME, n);
  while (n--) *to++ = Wire.read();
}

unsigned T1, P1;             // 補正の係数
int T2, T3, P[10], H2, H4, H5;
byte H1, H3;
int8_t H6;

void readCalibration() {
  byte b[24], h[7];
  readRegs(0x88, b, 24);
  T1 = b[0] | b[1] << 8;
  T2 = b[2] | b[3] << 8;
  T3 = b[4] | b[5] << 8;
  P1 = b[6] | b[7] << 8;
  for (byte k = 2; k <= 9; k++) P[k] = b[4 + 2 * k] | b[5 + 2 * k] << 8;
  readRegs(0xA1, &H1, 1);
  readRegs(0xE1, h, 7);
  H2 = h[0] | h[1] << 8;
  H3 = h[2];
  H4 = (int8_t)h[3] * 16 | (h[4] & 15);
  H5 = (int8_t)h[5] * 16 | h[4] >> 4;
  H6 = h[6];
}

void setup() {
  Serial.begin(9600);
  Wire.begin();
  byte id = 0;
  readRegs(0xD0, &id, 1);
  if (id != 0x60) {
    Serial.println("BME280 ?");           // つなぎ方・電源・アドレスを確かめる
    while (true) {}
  }
  readCalibration();
  writeReg(0xF2, 1);                      // 湿度を測る
  writeReg(0xF4, 0x27);                   // 温度と気圧も、続けて測る
  Wire.beginTransmission(LIGHT);
  Wire.write(0x10);                       // 明るさを 1 lx 刻みで、続けて測る
  Wire.endTransmission();
  delay(200);
}

void loop() {
  byte b[8];
  readRegs(0xF7, b, 8);
  float rawP = (long)b[0] << 12 | (long)b[1] << 4 | b[2] >> 4;
  float rawT = (long)b[3] << 12 | (long)b[4] << 4 | b[5] >> 4;
  float rawH = (unsigned)b[6] << 8 | b[7];

  float a = rawT / 131072.0 - T1 / 8192.0;
  float fine = (rawT / 16384.0 - T1 / 1024.0) * T2 + a * a * T3;

  float u = fine / 2 - 64000;
  float v = u * u * P[6] / 32768 + u * P[5] * 2;
  v = v / 4 + P[4] * 65536.0;
  u = (P[3] * u * u / 524288 + P[2] * u) / 524288;
  u = (1 + u / 32768) * P1;
  float p = (1048576 - rawP - v / 4096) * 6250 / u;
  p += (P[9] * p * p / 2147483648.0 + p * P[8] / 32768 + P[7]) / 16;

  float h = fine - 76800;
  h = (rawH - (H4 * 64.0 + H5 / 16384.0 * h)) * (H2 / 65536.0 * (1 + H6 / 67108864.0 * h * (1 + H3 / 67108864.0 * h)));
  h = h * (1 - H1 * h / 524288);

  Wire.requestFrom(LIGHT, (byte)2);
  unsigned light = Wire.read() << 8;
  light |= Wire.read();

  Serial.print(fine / 5120, 1);
  Serial.print(" C  ");
  Serial.print(h, 1);
  Serial.print(" %  ");
  Serial.print(p / 100, 1);
  Serial.print(" hPa  ");
  Serial.print(light / 1.2, 0);
  Serial.println(" lx");
  delay(1000);
}
