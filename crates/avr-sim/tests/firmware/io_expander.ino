// MCP23017 (I2C で入出力を 16 本増やす IC、アドレス 0x20) で LED 4 つを 2 進数で数えます。
// GPA0〜GPA3 に LED、GPB0 に押しボタン (GND へ)。押している間は数が減ります
#include <Wire.h>

const byte IO = 0x20;

void writeReg(byte reg, byte value) {
  Wire.beginTransmission(IO);
  Wire.write(reg);          // どのレジスタに
  Wire.write(value);        // 何を書くか
  Wire.endTransmission();
}

byte readReg(byte reg) {
  Wire.beginTransmission(IO);
  Wire.write(reg);
  Wire.endTransmission();
  Wire.requestFrom(IO, (byte)1);
  return Wire.read();
}

byte count = 0;

void setup() {
  Serial.begin(9600);
  Wire.begin();
  writeReg(0x00, 0xF0);     // IODIRA: GPA0〜3 を出力 (0)、残りは入力 (1)
  writeReg(0x0D, 0x01);     // GPPUB: GPB0 に中の引き上げ抵抗を入れる
}

void loop() {
  bool pressed = (readReg(0x13) & 0x01) == 0;   // GPIOB: 押すと Low
  if (pressed) count--; else count++;
  writeReg(0x12, count & 0x0F);                 // GPIOA: LED へ
  Serial.println(count & 0x0F);
  delay(250);
}
