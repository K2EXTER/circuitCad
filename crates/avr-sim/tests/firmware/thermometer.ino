// DS18B20 の温度を、MAX7219 につないだ 4 桁の 7 セグメント表示に出します (例: 23.5)。
// DS18B20 は 1 本の線 (D2)、MAX7219 は 3 本 (D11 DIN・D13 CLK・D10 LOAD)。ライブラリなしで書いてあります
const byte DQ = 2, LOAD = 10, DIN = 11, CLK = 13;

// ---- 1-Wire: 線を Low に引く時間の長さで、1 と 0 を送る
bool reset() {
  pinMode(DQ, OUTPUT);                    // Low に引く (出力の値は 0 のまま)
  delayMicroseconds(490);
  pinMode(DQ, INPUT);                     // 放すと、4.7kΩ が High に引き上げる
  delayMicroseconds(70);
  bool found = !digitalRead(DQ);          // センサーが Low に引き返せば、いる
  delayMicroseconds(410);
  return found;
}

void writeByte(byte v) {
  for (byte k = 0; k < 8; k++, v >>= 1) {
    noInterrupts();
    pinMode(DQ, OUTPUT);
    delayMicroseconds(v & 1 ? 3 : 60);    // 短い Low が 1、長い Low が 0
    pinMode(DQ, INPUT);
    interrupts();
    delayMicroseconds(v & 1 ? 60 : 5);
  }
}

byte readByte() {
  byte v = 0;
  for (byte k = 0; k < 8; k++) {
    noInterrupts();
    pinMode(DQ, OUTPUT);
    pinMode(DQ, INPUT);
    delayMicroseconds(4);
    v |= digitalRead(DQ) << k;            // センサーが Low に引いていれば 0
    interrupts();
    delayMicroseconds(55);
  }
  return v;
}

// ---- MAX7219: 番地と値の 16 ビットを送り、LOAD を High にすると取り込む
void display(byte reg, byte value) {
  digitalWrite(LOAD, LOW);
  shiftOut(DIN, CLK, MSBFIRST, reg);
  shiftOut(DIN, CLK, MSBFIRST, value);
  digitalWrite(LOAD, HIGH);
}

void setup() {
  Serial.begin(9600);
  pinMode(LOAD, OUTPUT);
  pinMode(DIN, OUTPUT);
  pinMode(CLK, OUTPUT);
  display(0x0F, 0);       // 試験の表示を切る
  display(0x09, 0x07);    // 右の 3 桁は、数を送ると数字の形にしてもらう (Code B)
  display(0x0B, 3);       // 4 桁使う
  display(0x0A, 8);       // 明るさ (0〜15)
  display(0x0C, 1);       // 表示を始める
}

void loop() {
  if (!reset()) {
    Serial.println("DS18B20 ?");          // つなぎ方と引き上げの抵抗を確かめる
    delay(1000);
    return;
  }
  writeByte(0xCC);                        // 1 個だけなので、番号は言わない
  writeByte(0x44);                        // 測り始める
  delay(760);                             // 12 ビットは 750 ms かかる
  reset();
  writeByte(0xCC);
  writeByte(0xBE);                        // 結果を読む
  int raw = readByte();
  raw |= readByte() << 8;
  int t = (raw * 10L + 8) >> 4;           // 1/16 ℃ の数を 0.1 ℃ の数に
  Serial.println(t / 10.0, 1);

  bool minus = t < 0;
  t = abs(t);
  display(3, t / 100 % 10);               // 10 の位
  display(2, t / 10 % 10 | 0x80);         // 1 の位と小数点
  display(1, t % 10);                     // 0.1 の位
  display(4, minus ? 0x01 : 0);           // いちばん左の桁: マイナスのとき横棒 (セグメント g)
}
