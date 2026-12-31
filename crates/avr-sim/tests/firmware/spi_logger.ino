// SPI の 3 本の線 (D11・D12・D13) に、ADC の MCP3008 と EEPROM の 25LC256 を一緒につなぎます。話す相手は CS で選びます。
// 2 秒ごとに、ボリュームの電圧と DHT22 の温度・湿度を測って EEPROM に残し、電源を入れ直すと前の続きから書きます
#include <SPI.h>

const byte ADC_CS = 10, MEM_CS = 9, DHT = 2;

int readAdc(byte ch) {
  digitalWrite(ADC_CS, LOW);
  SPI.transfer(1);                        // 始まりの合図
  int v = (SPI.transfer((8 | ch) << 4) & 3) << 8;
  v |= SPI.transfer(0);
  digitalWrite(ADC_CS, HIGH);
  return v;                               // 0〜1023
}

byte readMem(unsigned at) {
  digitalWrite(MEM_CS, LOW);
  SPI.transfer(3);
  SPI.transfer16(at);
  byte v = SPI.transfer(0);
  digitalWrite(MEM_CS, HIGH);
  return v;
}

void writeMem(unsigned at, byte v) {
  digitalWrite(MEM_CS, LOW);
  SPI.transfer(6);                        // 書いてよいと言う (毎回要る)
  digitalWrite(MEM_CS, HIGH);
  digitalWrite(MEM_CS, LOW);
  SPI.transfer(2);
  SPI.transfer16(at);
  SPI.transfer(v);
  digitalWrite(MEM_CS, HIGH);             // ここで書き始める
  delay(6);
}

// DHT22: 線を 1 ms 以上 Low に引いて放すと、40 ビットを返す (High が長いと 1)
bool readDht(float &t, float &h) {
  byte d[5];
  digitalWrite(DHT, LOW);
  pinMode(DHT, OUTPUT);
  delay(2);
  pinMode(DHT, INPUT_PULLUP);
  if (!pulseIn(DHT, HIGH, 1000)) return false;
  for (byte k = 0; k < 40; k++) d[k / 8] = d[k / 8] << 1 | (pulseIn(DHT, HIGH, 200) > 45);
  if ((byte)(d[0] + d[1] + d[2] + d[3]) != d[4]) return false;
  h = (d[0] << 8 | d[1]) / 10.0;
  t = ((d[2] & 0x7F) << 8 | d[3]) / 10.0;
  if (d[2] & 0x80) t = -t;
  return true;
}

byte count;

void setup() {
  Serial.begin(9600);
  pinMode(ADC_CS, OUTPUT);
  pinMode(MEM_CS, OUTPUT);
  digitalWrite(ADC_CS, HIGH);
  digitalWrite(MEM_CS, HIGH);
  SPI.begin();
  count = readMem(0);
  if (count == 0xFF) count = 0;           // 新しい EEPROM は全部 0xFF
  Serial.print(count);
  Serial.println(" records");
  delay(1200);                            // DHT22 は電源を入れて 1 秒待つ
}

void loop() {
  float volts = readAdc(0) * 5.0 / 1024, t = 0, h = 0;
  bool ok = readDht(t, h);
  Serial.print(volts, 2);
  Serial.print(" V  ");
  if (ok) {
    Serial.print(t, 1);
    Serial.print(" C  ");
    Serial.print(h, 1);
    Serial.println(" %");
  } else Serial.println("DHT22 ?");
  writeMem(1 + count, readAdc(0) >> 2);   // 1 回に 1 バイト残す
  writeMem(0, ++count);
  delay(2000);
}
