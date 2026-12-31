// INA219 (I2C、アドレス 0x40) で、負荷の電圧・電流・電力を 0.5 秒ごとにシリアルモニタへ出します。
// 電流は、0.1Ω の抵抗の両端の電圧から分かります (100 mA で 10 mV)
#include <Wire.h>

const byte INA = 0x40;

void writeReg(byte reg, unsigned value) {
  Wire.beginTransmission(INA);
  Wire.write(reg);
  Wire.write(value >> 8);
  Wire.write(value & 255);
  Wire.endTransmission();
}

int readReg(byte reg) {
  Wire.beginTransmission(INA);
  Wire.write(reg);
  Wire.endTransmission();
  Wire.requestFrom(INA, (byte)2);
  int high = Wire.read();
  return high << 8 | Wire.read();
}

void setup() {
  Serial.begin(9600);
  Wire.begin();
  writeReg(5, 4096);         // 0.1Ω で、電流を 0.1 mA 刻みにする (0.04096 ÷ 0.0001 ÷ 0.1)
  delay(10);
}

void loop() {
  float volts = (readReg(2) >> 3) * 0.004;    // 負荷の電圧 (4 mV 刻み。下の 3 ビットは別の印)
  float amps = readReg(4) * 0.0001;           // 電流
  float watts = readReg(3) * 0.002;           // 電力 (電流の刻みの 20 倍)
  Serial.print(volts, 2);
  Serial.print(" V  ");
  Serial.print(amps * 1000, 1);
  Serial.print(" mA  ");
  Serial.print(watts, 2);
  Serial.println(" W");
  delay(500);
}
