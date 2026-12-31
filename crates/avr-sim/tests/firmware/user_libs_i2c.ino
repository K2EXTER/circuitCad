// The parts on the I2C bus through the libraries most sketches use (tests/user_libs.rs, ignored: the ELF is not in the repository, as it holds
// the libraries' code). Adafruit BME280 Library 2.3.0, BH1750 1.3.0, Adafruit PWM Servo Driver Library 3.0.3, RTClib 2.1.4.
#include <Wire.h>
#include <Adafruit_BME280.h>
#include <BH1750.h>
#include <Adafruit_PWMServoDriver.h>
#include <RTClib.h>

Adafruit_BME280 bme;
BH1750 light;
Adafruit_PWMServoDriver pwm;  // 0x40
RTC_DS3231 rtc;

void setup() {
  Serial.begin(115200);
  Wire.begin();
  Serial.print("bme ");
  Serial.println(bme.begin(0x76));
  Serial.print("air ");
  Serial.print(bme.readTemperature(), 1);
  Serial.print(' ');
  Serial.print(bme.readHumidity(), 1);
  Serial.print(' ');
  Serial.println(bme.readPressure() / 100, 1);
  Serial.print("light ");
  Serial.print(light.begin());
  while (!light.measurementReady(true)) {}
  Serial.print(' ');
  Serial.println(light.readLightLevel(), 0);

  pwm.begin();
  pwm.setPWMFreq(50);
  pwm.setPWM(0, 0, 307);
  pwm.setPin(1, 4095);
  pwm.writeMicroseconds(2, 1500);
  Serial.print("pwm ");
  Serial.println(pwm.getPWM(0, true));

  Serial.print("rtc ");
  Serial.print(rtc.begin());
  Serial.print(rtc.lostPower());
  rtc.adjust(DateTime(2027, 2, 28, 23, 59, 58));
  Serial.println(rtc.lostPower());
  delay(2300);
  DateTime t = rtc.now();
  char text[] = "YYYY-MM-DD hh:mm:ss";
  Serial.println(t.toString(text));
  Serial.println(rtc.getTemperature(), 2);
  Serial.println("end");
}

void loop() {}
