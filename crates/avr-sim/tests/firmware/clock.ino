// DS1307 (I2C の時計、アドレス 0x68) の時刻を 1 秒ごとにシリアルモニタへ出します。
// 新しい DS1307 は止まっているので、そのときだけ時刻を合わせます。D13 の LED は秒が偶数の間光ります
#include <Wire.h>

const byte RTC = 0x68;

byte toBcd(byte v) { return v / 10 * 16 + v % 10; }     // 59 を 0x59 に
byte fromBcd(byte v) { return v / 16 * 10 + v % 16; }

void setTime(byte h, byte m, byte s) {
  Wire.beginTransmission(RTC);
  Wire.write(0);            // 秒のレジスタから
  Wire.write(toBcd(s));     // 秒の最上位のビット (CH) が 0 になり、時計が動き出す
  Wire.write(toBcd(m));
  Wire.write(toBcd(h));
  Wire.endTransmission();
}

void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(9600);
  Wire.begin();
  Wire.beginTransmission(RTC);
  Wire.write(0);
  Wire.endTransmission();
  Wire.requestFrom(RTC, (byte)1);
  if (Wire.read() & 0x80) setTime(12, 59, 57);          // CH が 1: 止まっている
}

byte last = 255;

void loop() {
  Wire.beginTransmission(RTC);
  Wire.write(0);
  Wire.endTransmission();
  Wire.requestFrom(RTC, (byte)3);
  byte s = fromBcd(Wire.read() & 0x7F);
  byte m = fromBcd(Wire.read());
  byte h = fromBcd(Wire.read() & 0x3F);
  if (s != last) {
    last = s;
    char text[9];
    sprintf(text, "%02d:%02d:%02d", h, m, s);
    Serial.println(text);
    digitalWrite(LED_BUILTIN, s % 2 == 0);
  }
  delay(20);
}
