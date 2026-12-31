// The register parts of c/i2c_chips.c with Wire alone (tests/chips.rs runs the ELF arduino-cli makes of this: chips.elf,
// `arduino-cli compile -b arduino:avr:nano --output-dir …`). One line for each thing asked of them.
#include <Wire.h>

const byte DAC = 0x60, ADC1 = 0x48, IO = 0x20, RTC = 0x68;

void put(byte addr, byte a) {
  Wire.beginTransmission(addr);
  Wire.write(a);
  Wire.endTransmission();
}

void put(byte addr, byte a, byte b) {
  Wire.beginTransmission(addr);
  Wire.write(a);
  Wire.write(b);
  Wire.endTransmission();
}

void put(byte addr, byte a, byte b, byte c) {
  Wire.beginTransmission(addr);
  Wire.write(a);
  Wire.write(b);
  Wire.write(c);
  Wire.endTransmission();
}

void show(const char *name, byte addr, byte n) {
  Serial.print(name);
  if (Wire.requestFrom(addr, n) == 0) Serial.print(" none");
  while (Wire.available()) {
    Serial.print(' ');
    Serial.print(Wire.read(), HEX);
  }
  Serial.println();
}

void setup() {
  Serial.begin(115200);
  Wire.begin();
  Wire.setWireTimeout(3000, true);

  // the DAC: a quarter in the fast mode, then three quarters kept in its EEPROM
  show("dac", DAC, 5);
  put(DAC, 0x04, 0x00);
  show("fast", DAC, 5);
  put(DAC, 0x60, 0xC0, 0x00);
  show("busy", DAC, 1);
  delay(30);
  show("kept", DAC, 5);

  // the ADC: AIN1 against GND, +-4.096 V, one shot at 128 a second; then AIN0 - AIN1, +-2.048 V
  put(ADC1, 0x01, 0xD3, 0x83);
  show("busy", ADC1, 2);
  delay(9);
  show("done", ADC1, 2);
  put(ADC1, 0x00);
  show("ain1", ADC1, 2);
  put(ADC1, 0x01, 0x85, 0x83);
  delay(9);
  put(ADC1, 0x00);
  show("diff", ADC1, 2);

  // the port expander: GPA0 an output (high), GPA1 a pulled-up input, GPB as it comes; an interrupt on GPB0's change
  put(IO, 0x00, 0xFE);
  put(IO, 0x0C, 0x02);
  put(IO, 0x12, 0x01);
  put(IO, 0x05, 0x01);
  put(IO, 0x12);
  show("port", IO, 2);
  delay(20);
  put(IO, 0x0F);
  show("intf", IO, 1);
  put(IO, 0x11);
  show("cap", IO, 1);
  put(IO, 0x0F);
  show("intf", IO, 1);

  // the clock: 23:59:58 on 28 February 2028, a leap year, and three seconds later
  Wire.beginTransmission(RTC);
  const byte t[] = {0x00, 0x58, 0x59, 0x23, 0x01, 0x28, 0x02, 0x28};
  Wire.write(t, 8);
  Wire.endTransmission();
  delay(3100);
  put(RTC, 0x00);
  show("time", RTC, 7);
  // in twelve hours, 11:59:59 pm on the last day of the century
  Wire.beginTransmission(RTC);
  const byte u[] = {0x00, 0x59, 0x59, 0x71, 0x05, 0x31, 0x12, 0x99};
  Wire.write(u, 8);
  Wire.endTransmission();
  delay(1100);
  put(RTC, 0x00);
  show("time", RTC, 7);
  // the DS3231's temperature and its status; alarm 1 at every second whose units match nothing is not set
  put(RTC, 0x0E);
  show("temp", RTC, 5);
  put(RTC, 0x0F, 0x00);
  put(RTC, 0x0F);
  show("stat", RTC, 1);
  // alarm 1 when the seconds are 03, on the INT pin
  Wire.beginTransmission(RTC);
  const byte a[] = {0x07, 0x03, 0x80, 0x80, 0x80};
  Wire.write(a, 5);
  Wire.endTransmission();
  put(RTC, 0x0E, 0x1D);
  Serial.println("end");
}

void loop() {}
