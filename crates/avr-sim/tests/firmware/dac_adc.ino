// SPI の DAC (MCP4921) で作った電圧を、ADC (MCP3208) で読み返します。どちらも 12 ビット (0〜4095) です。
// はじめに 5 段の電圧を出して読み比べ、そのあとは三角の波を出し続けます
#include <SPI.h>

const byte DAC_CS = 9, ADC_CS = 10;

void writeDac(int value) {
  digitalWrite(DAC_CS, LOW);
  SPI.transfer16(0x3000 | value);         // 上の 4 ビット: 1 倍で、出力を入れる
  digitalWrite(DAC_CS, HIGH);             // ここで電圧が変わる (LDAC は GND)
}

int readAdc(byte ch) {
  digitalWrite(ADC_CS, LOW);
  SPI.transfer(0x06 | ch >> 2);           // 始まりの合図と、1 本ずつ測るという指定
  int v = (SPI.transfer(ch << 6) & 15) << 8;
  v |= SPI.transfer(0);
  digitalWrite(ADC_CS, HIGH);
  return v;                               // 0〜4095
}

void setup() {
  Serial.begin(9600);
  pinMode(DAC_CS, OUTPUT);
  pinMode(ADC_CS, OUTPUT);
  digitalWrite(DAC_CS, HIGH);
  digitalWrite(ADC_CS, HIGH);
  SPI.begin();
  for (int v = 0; v < 4096; v += 1000) {
    writeDac(v);
    delay(5);                             // R と C が落ち着くまで
    Serial.print(v);
    Serial.print(" -> ");
    Serial.println(readAdc(0));
  }
}

void loop() {
  for (int v = 0; v < 4000; v += 100) { writeDac(v); delay(5); }
  for (int v = 4000; v > 0; v -= 100) { writeDac(v); delay(5); }
}
