// The parts of c/pin_parts.c through the libraries most sketches use, as their own examples do (tests/user_libs.rs, ignored: the ELF is not in
// the repository, as it holds the libraries' code). OneWire 2.3.8, DallasTemperature 4.1.0, DHT sensor library 1.4.7, Adafruit NeoPixel
// 1.16.0, LedControl 1.0.6, HX711 Arduino Library 0.7.5, NewPing 1.9.7, Adafruit MCP3008 1.3.3.
#include <OneWire.h>
#include <DallasTemperature.h>
#include <DHT.h>
#include <Adafruit_NeoPixel.h>
#include <LedControl.h>
#include <HX711.h>
#include <NewPing.h>
#include <Adafruit_MCP3008.h>

OneWire wire(2);
DallasTemperature temps(&wire);
DHT dht(3, DHT22);
Adafruit_NeoPixel leds(2, 6, NEO_GRB + NEO_KHZ800);
LedControl lc(A2, A1, A3, 2);
HX711 scale;
NewPing sonar(4, 5, 300);
Adafruit_MCP3008 adc, slow;

void setup() {
  Serial.begin(115200);
  temps.begin();
  Serial.print("found ");
  Serial.println(temps.getDeviceCount());
  temps.requestTemperatures();
  Serial.print("ds ");
  Serial.print(temps.getTempCByIndex(0), 2);
  Serial.print(' ');
  Serial.println(temps.getTempCByIndex(1), 2);

  dht.begin();
  delay(600);
  Serial.print("dht ");
  Serial.print(dht.readTemperature(), 1);
  Serial.print(' ');
  Serial.println(dht.readHumidity(), 1);

  leds.begin();
  leds.setPixelColor(0, leds.Color(2, 1, 3));
  leds.setPixelColor(1, leds.Color(255, 0, 128));
  leds.show();

  for (int k = 0; k < 2; k++) {
    lc.shutdown(k, false);
    lc.setIntensity(k, 8);
    lc.clearDisplay(k);
  }
  lc.setDigit(0, 2, 7, true);
  lc.setChar(0, 0, 'H', false);
  lc.setLed(1, 3, 1, true);

  Serial.print("cm ");
  Serial.println(sonar.ping_cm());

  adc.begin(10);
  Serial.print("adc ");
  Serial.print(adc.readADC(0));
  Serial.print(' ');
  Serial.println(adc.readADC(7));

  scale.begin(A4, A0);
  scale.set_scale(1000);
  Serial.print("hx ");
  Serial.print(scale.read_average(3));
  Serial.print(' ');
  Serial.println(scale.get_units(2), 1);
  scale.power_down();
  delay(5);
  scale.power_up();
  Serial.println(scale.read());
  Serial.println("end");
}

void loop() {}
