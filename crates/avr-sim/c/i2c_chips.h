// More parts on the chip's I2C bus, each a set of registers behind a pointer: a DAC (MCP4725), an ADC (ADS1115), a port expander
// (MCP23017), two clocks (DS1307, DS3231), and the measuring parts and the PWM of i2c_sensors.c. What their pins see of the circuit is given (`i2c_chip_set`), what they do to it is
// asked for (`i2c_chip_out`). See i2c_parts.h for the bus.
#pragma once
#include <stdint.h>
#include "sim_avr.h"
#include "avr_twi.h"

enum { CHIP_MCP4725 = 0, CHIP_ADS1115, CHIP_MCP23017, CHIP_DS1307, CHIP_DS3231, CHIP_INA219, CHIP_INA226, CHIP_LM75, CHIP_BH1750, CHIP_BME280, CHIP_PCA9685, CHIP_TMP102, CHIP_MCP3421, CHIP_ADS1015, CHIP_TMP117, CHIP_MCP9808, CHIP_MCP23008,
	CHIP_BMP280, CHIP_VEML7700 };

#define CHIP_IN 17
#define CHIP_OUT 18

typedef struct {
	int kind;
	uint8_t addr;
	int powered, present;
	double in[CHIP_IN];
	// the bytes heard since the start (the first one is the register pointer, but for the MCP4725)
	int got;
	uint8_t ptr, hi;
	// what it keeps: the MCP4725's EEPROM (2 bytes), a clock's registers and RAM (64 bytes); `writes` counts its changes
	uint8_t mem[64];
	uint32_t size, writes;
	uint8_t reg[32];       // MCP23017 (in the order of BANK = 0)
	uint16_t w[4];         // ADS1115: conversion, config, low and high threshold
	uint64_t t;            // when the conversion is done, the EEPROM written, or the clock's next second is
	int busy;
	int hits, alert;       // the ADS1115's comparator
	uint8_t pd, por;       // the MCP4725's power-down bits, now
	uint16_t dac;
	uint8_t snap[64];      // the clock's registers as a read found them
	uint8_t seen[2];       // the ports as last read or captured, for the interrupt on change
	int irq[2];
	// the parts of i2c_sensors.c: their registers by the address, or as words, and whether a result is ready
	uint8_t r8[256];
	uint16_t w16[8];
	int ready;
} chip_t;

typedef struct {
	avr_t * avr;
	avr_irq_t * in;
	chip_t c[8];
	int n, sel, reading;
} chips_t;

int chips_add(chips_t * b, int kind, uint8_t addr);
chip_t * chips_at(chips_t * b, uint8_t addr);
// returns whether the message was for one of them
int chips_twi(chips_t * b, avr_twi_msg_irq_t m);
// `powered`: it has its supply (it keeps its state); `present`: it answers as well (its bus wired and pulled up).
// `in`: MCP4725 none; ADS1115 AIN0..AIN3 and VDD in volts; MCP23017 GPA0..GPA7, GPB0..GPB7 and RESET as 0 / 1 (the MCP23008 is its first port alone); DS3231 the temperature
void chips_set(chips_t * b, chip_t * c, int powered, int present, const double * in, int n);
// MCP4725: the output as a share of VDD, the power-down bits. ADS1115: ALERT/RDY pulled low. MCP23017: per port pin 0 an input, 1 an
// input pulled up, 2 low, 3 high; then INTA and INTB: 0 low, 1 high, 2 let go. The clocks: SQW let go (1) or low (0), its frequency
// when it is a square wave faster than 1 Hz (else 0), the 32 kHz output on
void chips_out(chips_t * b, chip_t * c, double * out);

// i2c_sensors.c. `in`: INA219 and INA226 the volts from IN+ to IN- and of the bus; LM75 the temperature; BH1750 the light in lux; BME280 the
// temperature, the humidity in percent and the pressure in pascals; PCA9685 none; TMP102 the temperature; MCP3421 the volts from VIN+ to VIN-;
// TMP117 and MCP9808 the temperature, BMP280 as the BME280 (its humidity not used), VEML7700 the light in lux. `out`: INA226, LM75, TMP102,
// TMP117 and MCP9808 the alert (O.S.) pin pulled low;
// PCA9685 the share of the time each of the sixteen is high, their frequency, and whether they drive high as well (else open drain)
void sensors_reset(chips_t * b, chip_t * c);
void sensors_run(chips_t * b, chip_t * c);
void sensors_write(chips_t * b, chip_t * c, uint8_t d);
uint8_t sensors_read(chip_t * c);
void sensors_out(chip_t * c, double * out);
