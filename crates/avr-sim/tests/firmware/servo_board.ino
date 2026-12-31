// PCA9685 (I2C、アドレス 0x40) で、サーボ 2 つと LED を動かします。
// マイコンの足は A4・A5 の 2 本だけ。パルスは PCA9685 が作り続けるので、スケッチは角度が変わるときだけ書きます
#include <Wire.h>

const byte PWM = 0x40;

void writeReg(byte reg, byte value) {
  Wire.beginTransmission(PWM);
  Wire.write(reg);
  Wire.write(value);
  Wire.endTransmission();
}

// ch 番の出力を、1 周期 (4096) のうち width の間 High にする
void setWidth(byte ch, unsigned width) {
  Wire.beginTransmission(PWM);
  Wire.write(6 + 4 * ch);
  Wire.write(0);
  Wire.write(0);
  Wire.write(width & 255);
  Wire.write(width >> 8);
  Wire.endTransmission();
}

// 0〜180 度を、サーボの 0.544〜2.4 ms のパルスにする (50 Hz の 1 周期は 20 ms)
void setAngle(byte ch, int angle) {
  setWidth(ch, map(angle, 0, 180, 111, 492));
}

void setup() {
  Wire.begin();
  writeReg(0, 0x10);         // 眠らせてから (この間だけ周波数を変えられる)
  writeReg(0xFE, 121);       // 25 MHz ÷ 4096 ÷ 50 Hz − 1
  writeReg(0, 0x20);         // 起こす。続けて書くとき番地が自動で進む
  delay(1);
}

void loop() {
  setAngle(0, 30);
  setAngle(1, 150);
  setWidth(15, 400);         // LED は暗く
  delay(1000);
  setAngle(0, 150);
  setAngle(1, 30);
  setWidth(15, 4000);        // LED は明るく
  delay(1000);
}
