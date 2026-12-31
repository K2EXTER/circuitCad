// A thermometer with a bar of eight LEDs: the MCP9808 measures, the MCP23008 lights one LED at 20 deg C and one more for every 2 degrees.
// Both are on the same two wires, A4 (SDA) and A5 (SCL).
#include <Wire.h>

const byte SENSOR = 0x18, PORT = 0x20;

void setPort(byte reg, byte value) {
  Wire.beginTransmission(PORT);
  Wire.write(reg);
  Wire.write(value);
  Wire.endTransmission();
}

float readTemperature() {
  Wire.beginTransmission(SENSOR);
  Wire.write(5);                 // the register of the temperature
  Wire.endTransmission(false);
  Wire.requestFrom(SENSOR, (byte)2);
  int v = (Wire.read() & 0x1F) << 8;
  v |= Wire.read();
  if (v & 0x1000) v -= 0x2000;   // below zero
  return v / 16.0;
}

void setup() {
  Serial.begin(9600);
  Wire.begin();
  setPort(0x00, 0x00);           // IODIR: all eight are outputs
  delay(300);                    // the first measurement takes 250 ms
}

void loop() {
  float t = readTemperature();
  int n = constrain((int)((t - 18) / 2), 0, 8);
  setPort(0x09, (1 << n) - 1);   // GPIO: the lowest n are high
  Serial.print(t, 2);
  Serial.print(" C ");
  Serial.println(n);
  delay(500);
}
