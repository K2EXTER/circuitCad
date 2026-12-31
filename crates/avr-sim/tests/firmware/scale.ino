// HX711 でロードセル (ひずみゲージのブリッジ) を読み、重さをシリアルモニタへ出します。
// 起動したときを 0 とします (風袋引き)
const byte SCK_PIN = 2, DOUT = 3;
const float PER_GRAM = 429.67;            // 1 g あたりの数。分かっている重りを載せて決める

long readRaw() {
  while (digitalRead(DOUT)) {}            // Low になったら、測り終わっている
  long v = 0;
  for (byte k = 0; k < 24; k++) {
    digitalWrite(SCK_PIN, HIGH);
    v = v << 1 | digitalRead(DOUT);
    digitalWrite(SCK_PIN, LOW);
  }
  digitalWrite(SCK_PIN, HIGH);            // 25 回目: 次も A の側を 128 倍で
  digitalWrite(SCK_PIN, LOW);
  return v << 8 >> 8;                     // 24 ビットの符号を広げる
}

long zero;

void setup() {
  Serial.begin(9600);
  pinMode(SCK_PIN, OUTPUT);
  zero = readRaw();
  Serial.println("ready");
}

void loop() {
  long raw = readRaw();
  Serial.print((raw - zero) / PER_GRAM, 1);
  Serial.println(" g");
  delay(400);
}
