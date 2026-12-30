// 24LC256 (I2C の EEPROM、アドレス 0x50) に、動き出した回数を残します。
// 電源を切って入れ直すと 1 つ増え、D13 の LED がその回数だけ光ります
#include <Wire.h>

const byte EE = 0x50;

byte readByte(unsigned int addr) {
  Wire.beginTransmission(EE);
  Wire.write(addr >> 8);    // アドレスは上の桁から 2 バイト
  Wire.write(addr & 0xFF);
  Wire.endTransmission(false);
  Wire.requestFrom(EE, (byte)1);
  return Wire.read();
}

void writeByte(unsigned int addr, byte value) {
  Wire.beginTransmission(EE);
  Wire.write(addr >> 8);
  Wire.write(addr & 0xFF);
  Wire.write(value);
  Wire.endTransmission();
  delay(5);                 // 書き終わるまで待つ (最大 5 ms)
}

void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(9600);
  Wire.begin();
  byte count = readByte(0);
  if (count == 0xFF) count = 0;   // 何も書いていない EEPROM は 0xFF
  count++;
  writeByte(0, count);
  Serial.print("start ");
  Serial.println(count);
  for (byte i = 0; i < count; i++) {
    digitalWrite(LED_BUILTIN, HIGH);
    delay(200);
    digitalWrite(LED_BUILTIN, LOW);
    delay(300);
  }
}

void loop() {
}
