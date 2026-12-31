// HC-SR04 で測った距離で、フルカラー LED (WS2812B) 4 個の光り方を変えます。
// 近いほどたくさん光り、緑 → 黄 → 赤に変わります (車のバックのセンサーと同じしくみ)
const byte TRIG = 3, ECHO = 4;            // LED は D6 (下の PORTD の 6 番)
const byte LEDS = 4;

// 1 バイトを上の桁から送る。0 は 0.4 µs、1 は 0.8 µs の High (デジタルの足の命令では間に合わないので、レジスタを直接書く)
void sendByte(byte v) {
  for (byte k = 0; k < 8; k++, v <<= 1) {
    if (v & 0x80) {
      PORTD |= _BV(6);
      __builtin_avr_delay_cycles(11);
      PORTD &= ~_BV(6);
    } else {
      PORTD |= _BV(6);
      __builtin_avr_delay_cycles(4);
      PORTD &= ~_BV(6);
      __builtin_avr_delay_cycles(6);
    }
  }
}

void show(byte count, byte red, byte green) {
  noInterrupts();                         // 途中で割り込まれると、色が崩れる
  for (byte k = 0; k < LEDS; k++) {
    sendByte(k < count ? green : 0);      // 緑・赤・青の順
    sendByte(k < count ? red : 0);
    sendByte(0);
  }
  interrupts();
}

void setup() {
  Serial.begin(9600);
  pinMode(TRIG, OUTPUT);
  pinMode(6, OUTPUT);
}

void loop() {
  digitalWrite(TRIG, HIGH);               // 10 µs の High で測り始める
  delayMicroseconds(10);
  digitalWrite(TRIG, LOW);
  unsigned long us = pulseIn(ECHO, HIGH, 40000);
  int cm = us / 58;                       // 音が 1 cm を往復する時間
  Serial.print(cm);
  Serial.println(" cm");

  if (cm > 200 || us == 0) show(0, 0, 0);
  else if (cm > 100) show(1, 0, 60);
  else if (cm > 50) show(2, 0, 60);
  else if (cm > 20) show(3, 60, 40);
  else show(4, 80, 0);
  delay(100);
}
