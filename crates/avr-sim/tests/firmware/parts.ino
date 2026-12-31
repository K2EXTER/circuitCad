// The parts of c/pin_parts.c, each spoken to by its data sheet with the core's own functions (tests/parts.rs runs the ELF arduino-cli makes of
// this: parts.elf, `arduino-cli compile -b arduino:avr:nano --output-dir …`). One line for each thing asked of them.
#include <SPI.h>

const byte ADC_CS = 10, EE_CS = 9, RAM_CS = 8, LOAD = A3, CLK = A1, DIN = A2, DQ = 2, DHT = 3, TRIG = 4, ECHO = 5, LEDS = 6, SCK2 = A0, DOUT = A4;

void row(const char *name, long a, long b, long c, long d) {
  const long all[] = { a, b, c, d };
  Serial.print(name);
  for (long v : all) {
    Serial.print(' ');
    Serial.print(v);
  }
  Serial.println();
}

// ---- SPI
int adc(byte cmd) {
  digitalWrite(ADC_CS, LOW);
  SPI.transfer(1);
  int v = (SPI.transfer(cmd << 4) & 3) << 8;
  v |= SPI.transfer(0);
  digitalWrite(ADC_CS, HIGH);
  return v;
}

byte ee(byte cs, byte cmd) {
  digitalWrite(cs, LOW);
  SPI.transfer(cmd);
  byte v = SPI.transfer(0);
  digitalWrite(cs, HIGH);
  return v;
}

void ee1(byte cs, byte cmd) {
  digitalWrite(cs, LOW);
  SPI.transfer(cmd);
  digitalWrite(cs, HIGH);
}

void led(byte reg, byte a, byte b) {
  digitalWrite(LOAD, LOW);
  shiftOut(DIN, CLK, MSBFIRST, reg);  // the second in the chain
  shiftOut(DIN, CLK, MSBFIRST, b);
  shiftOut(DIN, CLK, MSBFIRST, reg);
  shiftOut(DIN, CLK, MSBFIRST, a);
  digitalWrite(LOAD, HIGH);
}

// ---- 1-Wire
bool owReset() {
  pinMode(DQ, OUTPUT);
  digitalWrite(DQ, LOW);
  delayMicroseconds(490);
  pinMode(DQ, INPUT);
  delayMicroseconds(70);
  bool there = !digitalRead(DQ);
  delayMicroseconds(410);
  return there;
}

void owBit(bool b) {
  noInterrupts();
  pinMode(DQ, OUTPUT);
  if (b) delayMicroseconds(3);
  else delayMicroseconds(60);
  pinMode(DQ, INPUT);
  interrupts();
  delayMicroseconds(b ? 60 : 5);
}

bool owRead() {
  noInterrupts();
  pinMode(DQ, OUTPUT);
  pinMode(DQ, INPUT);
  delayMicroseconds(4);
  bool b = digitalRead(DQ);
  interrupts();
  delayMicroseconds(55);
  return b;
}

void owWrite(byte v) {
  for (byte k = 0; k < 8; k++) owBit(v >> k & 1);
}

byte owByte() {
  byte v = 0;
  for (byte k = 0; k < 8; k++) v |= owRead() << k;
  return v;
}

byte crc(const byte *d, byte n) {
  byte c = 0;
  while (n--) {
    c ^= *d++;
    for (byte k = 0; k < 8; k++) c = c & 1 ? c >> 1 ^ 0x8C : c >> 1;
  }
  return c;
}

// the ROM numbers on the wire, found one after the other
byte roms[4][8];
byte owSearch() {
  byte n = 0;
  int last = -1;
  while (n < 4) {
    if (!owReset()) return n;
    owWrite(0xF0);
    int fork = -1;
    for (int k = 0; k < 64; k++) {
      bool a = owRead(), b = owRead(), pick = a;
      if (!a && !b) {
        pick = k < last ? roms[n - 1][k >> 3] >> (k & 7) & 1 : k == last;
        if (!pick) fork = k;
      }
      owBit(pick);
      if (pick) roms[n][k >> 3] |= 1 << (k & 7);
    }
    n++;
    if ((last = fork) < 0) break;
  }
  return n;
}

int owTemp(const byte *rom) {
  byte d[9];
  owReset();
  owWrite(0x55);
  for (byte k = 0; k < 8; k++) owWrite(rom[k]);
  owWrite(0xBE);
  for (byte k = 0; k < 9; k++) d[k] = owByte();
  return crc(d, 9) ? -9999 : d[1] << 8 | d[0];
}

// ---- DHT22
bool dht(byte *d) {
  digitalWrite(DHT, LOW);
  pinMode(DHT, OUTPUT);
  delay(2);
  pinMode(DHT, INPUT_PULLUP);
  if (!pulseIn(DHT, HIGH, 1000)) return false;
  for (byte k = 0; k < 40; k++) d[k >> 3] = d[k >> 3] << 1 | (pulseIn(DHT, HIGH, 200) > 45);
  return (byte)(d[0] + d[1] + d[2] + d[3]) == d[4];
}

// ---- WS2812B on D6: 0.4 us or 0.8 us High for each bit
void colour(byte g, byte r, byte b) {
  const byte all[] = { g, r, b };
  noInterrupts();
  for (byte v : all)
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
  interrupts();
}

// ---- HX711
long scale(byte clocks) {
  long v = 0;
  while (digitalRead(DOUT)) {}
  for (byte k = 0; k < clocks; k++) {
    digitalWrite(SCK2, HIGH);
    if (k < 24) v = v << 1 | digitalRead(DOUT);
    digitalWrite(SCK2, LOW);
  }
  return v << 8 >> 8;
}

void setup() {
  Serial.begin(115200);
  const byte outs[] = { ADC_CS, EE_CS, RAM_CS, LOAD, CLK, DIN, TRIG, LEDS, SCK2 };
  for (byte p : outs) pinMode(p, OUTPUT);
  for (byte k = 0; k < 3; k++) digitalWrite(outs[k], HIGH);
  SPI.begin();
  row("adc", adc(8), adc(9), adc(15), adc(0));

  // the EEPROM: no write without WREN; a page goes round inside itself
  row("ee", ee(EE_CS, 5), 0, 0, 0);
  ee1(EE_CS, 6);
  row("wren", ee(EE_CS, 5), 0, 0, 0);
  digitalWrite(EE_CS, LOW);
  const byte w[] = { 2, 0x01, 0x3F, 11, 22, 33 };
  for (byte v : w) SPI.transfer(v);
  digitalWrite(EE_CS, HIGH);
  byte busy = ee(EE_CS, 5);
  delay(6);
  byte got[4];
  digitalWrite(EE_CS, LOW);
  const byte r[] = { 3, 0x01, 0x3F };
  for (byte v : r) SPI.transfer(v);
  got[0] = SPI.transfer(0);
  got[1] = SPI.transfer(0);
  digitalWrite(EE_CS, HIGH);
  digitalWrite(EE_CS, LOW);
  SPI.transfer(3);
  SPI.transfer(1);
  SPI.transfer(0);
  got[2] = SPI.transfer(0);
  got[3] = SPI.transfer(0);
  digitalWrite(EE_CS, HIGH);
  row("page", busy, got[0], got[1], got[2]);

  // the RAM, past its first 64 KB
  digitalWrite(RAM_CS, LOW);
  const byte s[] = { 2, 1, 0x23, 0x45, 77, 88 };
  for (byte v : s) SPI.transfer(v);
  digitalWrite(RAM_CS, HIGH);
  digitalWrite(RAM_CS, LOW);
  const byte q[] = { 3, 1, 0x23, 0x45 };
  for (byte v : q) SPI.transfer(v);
  got[0] = SPI.transfer(0);
  got[1] = SPI.transfer(0);
  digitalWrite(RAM_CS, HIGH);
  row("ram", got[0], got[1], ee(RAM_CS, 5), 0);

  // two display drivers in a chain: numbers on the first, dots on the second
  led(15, 0, 0);
  led(11, 3, 7);
  led(9, 0xFF, 0);
  led(10, 7, 15);
  led(12, 1, 1);
  led(1, 5, 0x81);
  led(4, 0x8A, 0x42);

  byte found = owSearch();
  row("ow", found, crc(roms[0], 8), roms[0][1], roms[1][1]);
  int before = owTemp(roms[0]);
  owReset();
  owWrite(0xCC);
  owWrite(0x44);
  bool working = !owRead();
  unsigned long t = millis();
  while (!owRead()) {}
  t = millis() - t;
  row("conv", before, working, t > 700 && t < 800, 0);
  row("temp", owTemp(roms[0]), owTemp(roms[1]), 0, 0);

  byte d[5] = { 0 };
  bool early = dht(d);
  delay(500);
  bool ok = dht(d);
  row("dht", early, ok, d[0] << 8 | d[1], (int)(d[2] << 8 | d[3]));

  colour(1, 2, 3);
  colour(255, 0, 128);
  colour(16, 32, 64);

  digitalWrite(TRIG, HIGH);
  delayMicroseconds(10);
  digitalWrite(TRIG, LOW);
  while (!digitalRead(ECHO)) {}
  unsigned long up = micros();
  while (digitalRead(ECHO)) {}
  up = micros() - up;
  delay(1);
  digitalWrite(TRIG, HIGH);
  delayMicroseconds(10);
  digitalWrite(TRIG, LOW);
  row("sonar", (up + 29) / 58, pulseIn(ECHO, HIGH, 40000), 0, 0);

  long a = scale(25), b = scale(26), c = scale(25);
  row("scale", a, b, c, 0);
  Serial.println("end");
}

void loop() {}
