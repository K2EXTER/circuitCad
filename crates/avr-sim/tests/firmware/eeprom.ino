// A 24-series EEPROM with Wire alone (tests/eeprom.rs runs the ELF arduino-cli makes of this: eeprom.elf,
// `arduino-cli compile -b arduino:avr:nano --output-dir …`). D2 high: two address bytes (24LC256), low: one (24LC02B).
#include <Wire.h>

const byte EE = 0x50;
bool two;

void at(unsigned a) {
  Wire.beginTransmission(EE);
  if (two) Wire.write(a >> 8);
  Wire.write(a & 0xFF);
}

byte poll() {
  Wire.beginTransmission(EE);
  return Wire.endTransmission();
}

int get(unsigned a) {
  at(a);
  if (Wire.endTransmission(false) != 0) return -1;
  if (Wire.requestFrom(EE, (byte)1) != 1) return -1;
  return Wire.read();
}

void setup() {
  Serial.begin(9600);
  Wire.begin();
  Wire.setWireTimeout(3000, true);
  pinMode(2, INPUT);
  two = digitalRead(2);
  Serial.print("first=");
  Serial.println(get(5));
  // ten bytes from address 4: the small chip's page (8 bytes) wraps
  at(4);
  for (byte i = 0; i < 10; i++) Wire.write(100 + i);
  Wire.endTransmission();
  Serial.print("busy=");
  Serial.println(poll());
  unsigned long t = millis();
  while (poll() != 0 && millis() - t < 50) {}
  Serial.print("ms=");
  Serial.println(millis() - t);
  // read on from 0 in one go
  at(0);
  Wire.endTransmission(false);
  Wire.requestFrom(EE, (byte)16);
  while (Wire.available()) {
    Serial.print(Wire.read());
    Serial.print(' ');
  }
  Serial.println();
}

void loop() {}
