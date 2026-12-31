// The parts wired to the chip's own pins and talked to by their levels and their timing, cycle by cycle (the circuit beside it is only looked
// at each millisecond): on SPI, moved by the SPI unit or by the program itself (shiftOut), the ADCs MCP3008, MCP3202, MCP3204 and MCP3208, the
// potentiometer MCP4131, the DACs MCP4921 and MCP4922, the display driver MAX7219, the EEPROM 25LC256 and the RAM 23LC1024; on one wire the thermometer DS18B20, the DHT22 and the chain of WS2812B; the distance meter HC-SR04 and
// the load cell's ADC HX711.
#ifndef CCAVR_PIN_PARTS_H
#define CCAVR_PIN_PARTS_H

#include <stdint.h>
#include "sim_avr.h"
#include "sim_irq.h"

// (the numbers are `PinPart`'s in src/lib.rs, as is what each takes and gives)
enum { PART_MCP3008, PART_MAX7219, PART_25LC256, PART_23LC1024, PART_DS18B20, PART_DHT22, PART_WS2812B, PART_HCSR04, PART_HX711, PART_MCP3208, PART_MCP3204, PART_MCP4922, PART_MCP3202,
	PART_MCP4131 };

#define PART_WIRES 4
#define PART_IN 9
#define PART_OUT 10

typedef struct pinparts_t pinparts_t;

pinparts_t * pinparts_new(avr_t * avr, int * driving);
void pinparts_free(pinparts_t * b);

// a part whose wires go to these pins (port 0: to none of them); `num`: the DS18B20's serial number, how many WS2812B are on the wire, the
// MAX7219 before it in a chain (its number + 1; 0: none). Gives its number, or -1
int pinparts_add(pinparts_t * b, int kind, const uint8_t * ports, const uint8_t * bits, uint32_t num);
void pinparts_set(pinparts_t * b, int id, int powered, const double * in, int n);
void pinparts_out(pinparts_t * b, int id, double * out);
uint8_t * pinparts_mem(pinparts_t * b, int id, uint32_t * size, uint32_t * writes);

// the level the circuit gives a pin: 1 if a part's wire is on it and takes care of the level itself
int pinparts_idle(pinparts_t * b, uint8_t port, uint8_t bit, int level);
// whether a part's wire is on a pin
int pinparts_on(pinparts_t * b, uint8_t port, uint8_t bit);
// a byte moved by the SPI unit: what comes back on MISO (-1: no part is there)
int pinparts_spi(pinparts_t * b, uint8_t byte, int lsb_first, uint8_t sck, uint8_t mosi, uint8_t miso);

#endif
