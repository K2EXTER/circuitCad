// The measuring parts among the register parts of i2c_chips.h, and the sixteen-channel PWM. From the data sheets: TI INA219 (SBOS448G,
// section 8.6) and INA226 (SBOS547C, section 7), TI LM75B (SNIS153D, section 7.6), ROHM BH1750FVI (11046EDT01), Bosch BME280 (BST-BME280-DS002
// 1.24, sections 4 and 5), NXP PCA9685 (Rev. 4, section 7.3), TI TMP102 (SBOS397I, sections 6.4 and 6.5), Microchip MCP3421
// (DS22003E, sections 4 and 5), TI TMP117 (SNOSD82D, sections 7.4 and 7.6), Microchip MCP9808 (DS25095A, section 5), Bosch BMP280
// (BST-BMP280-DS001 1.26, sections 3 and 4), Vishay VEML7700 (84286 Rev. 1.8, pages 6 to 9).
#include <math.h>
#include <string.h>
#include "i2c_chips.h"

static uint64_t secs(chips_t * b, double s) { return (uint64_t)(s * b->avr->frequency); }

static int16_t word(double x) { return (int16_t)(x > 32767 ? 32767 : x < -32768 ? -32768 : floor(x + 0.5)); }

// a part whose registers are words: the pointer, then the high byte first
static uint8_t word_read(uint16_t v, int k) { return k % 2 ? (uint8_t)v : (uint8_t)(v >> 8); }

// ---- INA219 and INA226: w16 0 configuration, 1 shunt, 2 bus, 3 power, 4 current, 5 calibration, 6 mask/enable, 7 alert limit
static double ina_time(chip_t * c) {
	static const double CT[8] = { 140e-6, 204e-6, 332e-6, 588e-6, 1.1e-3, 2.116e-3, 4.156e-3, 8.244e-3 };
	static const int AVG[8] = { 1, 4, 16, 64, 128, 256, 512, 1024 };
	uint16_t cfg = c->w16[0];
	int mode = cfg & 7;
	double t = 0;
	if (c->kind == CHIP_INA226) {
		if (mode & 1) t += CT[(cfg >> 3) & 7];
		if (mode & 2) t += CT[(cfg >> 6) & 7];
		return t * AVG[(cfg >> 9) & 7];
	}
	for (int i = 0; i < 2; i++) {
		// the shunt's setting, then the bus's: 9 to 12 bits, or 12 bits averaged over 1 to 128 samples
		int a = (cfg >> (i ? 7 : 3)) & 15;
		static const double BITS[4] = { 84e-6, 148e-6, 276e-6, 532e-6 };
		if (mode & (1 << i)) t += (a & 8) ? 532e-6 * (1 << (a & 7)) : BITS[a & 3];
	}
	return t;
}

static void ina_start(chips_t * b, chip_t * c) {
	int mode = c->w16[0] & 7;
	// (mode 4 is off; on the INA226 like 0, on the INA219 the ADC off)
	c->busy = (mode & 3) != 0;
	c->alert = 0;
	if (c->busy) c->t = b->avr->cycle + secs(b, ina_time(c));
}

static void ina_measure(chip_t * c) {
	int big = c->kind == CHIP_INA226, mode = c->w16[0] & 7;
	double shunt = c->in[0], bus = c->in[1] < 0 ? 0 : c->in[1];
	if (mode & 1) {
		double top = big ? 0.08192 : 0.04 * (1 << ((c->w16[0] >> 11) & 3));
		shunt = shunt > top ? top : shunt < -top ? -top : shunt;
		c->w16[1] = (uint16_t)word(shunt / (big ? 2.5e-6 : 10e-6));
	}
	if (mode & 2) {
		double top = big ? 36 : (c->w16[0] & 0x2000) ? 32 : 16;
		bus = bus > top ? top : bus;
		c->w16[2] = big ? (uint16_t)word(bus / 1.25e-3) : (uint16_t)((uint16_t)word(bus / 4e-3) << 3);
	}
	double volts = big ? c->w16[2] : c->w16[2] >> 3;
	double amps = (double)(int16_t)c->w16[1] * c->w16[5] / (big ? 2048 : 4096);
	int over = fabs(amps) > 32767;
	c->w16[4] = (uint16_t)word(amps);
	double power = fabs((double)(int16_t)c->w16[4]) * volts / (big ? 20000 : 5000);
	over |= power > 65535;
	c->w16[3] = (uint16_t)(power > 65535 ? 65535 : power);
	c->ready = 1;
	if (!big) {
		c->w16[2] = (uint16_t)((c->w16[2] & ~3) | 2 | over);
		return;
	}
	// the alert: one function at a time, the highest bit that is set
	uint16_t m = c->w16[6], lim = c->w16[7];
	int16_t s = (int16_t)c->w16[1];
	int hit = (m & 0x8000) ? s > (int16_t)lim : (m & 0x4000) ? s < (int16_t)lim : (m & 0x2000) ? c->w16[2] > lim : (m & 0x1000) ? c->w16[2] < lim : (m & 0x0800) ? c->w16[3] > lim : 0;
	c->w16[6] = (uint16_t)((m & ~0x000c) | 0x0008 | (over ? 4 : 0));
	if (hit) c->w16[6] |= 0x0010;
	else if (!(m & 1)) c->w16[6] &= ~0x0010;
	c->alert = (c->w16[6] & 0x0010) != 0 || (m & 0x0400);
}

static void ina_run(chips_t * b, chip_t * c) {
	if (!c->busy || b->avr->cycle < c->t) return;
	ina_measure(c);
	if (!(c->w16[0] & 4)) { c->busy = 0; return; } // triggered: once
	uint64_t per = secs(b, ina_time(c)) + 1;
	while (c->t <= b->avr->cycle) c->t += per;
}

static void ina_write(chips_t * b, chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d; return; }
	if (c->got == 1) { c->hi = d; return; }
	if (c->got > 2) return;
	uint16_t v = (uint16_t)(c->hi << 8 | d);
	if (c->ptr == 0) {
		if (v & 0x8000) { sensors_reset(b, c); return; }
		c->w16[0] = v;
		c->w16[2] &= c->kind == CHIP_INA219 ? (uint16_t)~2 : 0xffff;
		ina_start(b, c);
	} else if (c->ptr == 5) c->w16[5] = c->kind == CHIP_INA219 ? v & 0xfffe : v & 0x7fff;
	else if (c->kind == CHIP_INA226 && c->ptr == 6) c->w16[6] = (uint16_t)((v & 0xfc03) | (c->w16[6] & 0x001c));
	else if (c->kind == CHIP_INA226 && c->ptr == 7) c->w16[7] = v;
}

static uint8_t ina_read(chip_t * c, int k) {
	uint16_t v = 0;
	if (c->ptr < (c->kind == CHIP_INA226 ? 8 : 6)) v = c->w16[c->ptr];
	else if (c->kind == CHIP_INA226 && c->ptr == 0xfe) v = 0x5449;
	else if (c->kind == CHIP_INA226 && c->ptr == 0xff) v = 0x2260;
	uint8_t out = word_read(v, k);
	if (k == 1) {
		// reading the power (INA219) or the mask register (INA226) clears "conversion ready", and a latched alert
		if (c->kind == CHIP_INA219 && c->ptr == 3) c->w16[2] &= (uint16_t)~2;
		if (c->kind == CHIP_INA226 && c->ptr == 6) {
			c->w16[6] &= (uint16_t)~0x0008;
			if (c->w16[6] & 1) c->w16[6] &= (uint16_t)~0x0010;
			c->alert = (c->w16[6] & 0x0010) != 0;
		}
	}
	return out;
}

// ---- LM75B: w16 0 temperature, 2 THYST, 3 TOS (degrees in the high byte, a half in bit 7); reg[0] the configuration
static void lm75_run(chips_t * b, chip_t * c) {
	static const int FAULTS[4] = { 1, 2, 4, 6 };
	if (c->reg[0] & 1) { c->t = b->avr->cycle + secs(b, 0.1); return; } // shut down
	if (b->avr->cycle < c->t) return;
	while (c->t <= b->avr->cycle) c->t += secs(b, 0.1);
	double t = c->in[0] < -55 ? -55 : c->in[0] > 125 ? 125 : c->in[0];
	int16_t now = (int16_t)(floor(t * 2 + 0.5) * 128);
	c->w16[0] = (uint16_t)now;
	int need = FAULTS[(c->reg[0] >> 3) & 3], off = (c->reg[0] & 2) ? c->ready : c->alert;
	// comparator: on above TOS, off below THYST. interrupt: each crossing pulls until a register is read (`ready`: above TOS was the last)
	int cross = off ? now < (int16_t)c->w16[2] : now > (int16_t)c->w16[3];
	c->hits = cross ? c->hits + 1 : 0;
	if (c->hits < need) return;
	c->hits = 0;
	c->ready = !off;
	c->alert = (c->reg[0] & 2) ? 1 : !off;
}

static void lm75_write(chip_t * c, uint8_t d) {
	if (c->got == 0) c->ptr = d & 3;
	else if (c->ptr == 1) c->reg[0] = d & 0x1f;
	else if (c->ptr >= 2) {
		if (c->got == 1) c->hi = d;
		else if (c->got == 2) c->w16[c->ptr] = (uint16_t)((c->hi << 8 | d) & 0xff80);
	}
}

static uint8_t lm75_read(chip_t * c, int k) {
	if (c->reg[0] & 2) c->alert = 0;
	return c->ptr == 1 ? c->reg[0] : word_read(c->w16[c->ptr], k);
}

// ---- BH1750: reg[0] the measurement time (69), reg[1] the mode running (0: none), reg[2] powered on
static double bh_time(chip_t * c) { return ((c->reg[1] & 3) == 3 ? 0.016 : 0.12) * c->reg[0] / 69.0; }

static void bh_run(chips_t * b, chip_t * c) {
	if (!c->reg[1] || b->avr->cycle < c->t) return;
	int m = c->reg[1];
	// 1.2 counts a lux at the usual time; twice as many in the half-lux mode, steps of four lux in the quick one
	double n = c->in[0] * 1.2 * c->reg[0] / 69.0 * ((m & 3) == 1 ? 2 : 1);
	n = n < 0 ? 0 : n > 65535 ? 65535 : n;
	c->w16[0] = (uint16_t)(n + 0.01); // (300 lx is not 359.999)
	if ((m & 3) == 3) c->w16[0] &= (uint16_t)~3;
	if (m & 0x20) { c->reg[1] = 0; c->reg[2] = 0; return; } // once, and off
	uint64_t per = secs(b, bh_time(c)) + 1;
	while (c->t <= b->avr->cycle) c->t += per;
}

static void bh_write(chips_t * b, chip_t * c, uint8_t d) {
	if (d == 0x00) { c->reg[1] = 0; c->reg[2] = 0; }
	else if (d == 0x01) c->reg[2] = 1;
	else if (d == 0x07) { if (c->reg[2]) c->w16[0] = 0; }
	else if ((d & 0xf8) == 0x40) c->reg[0] = (uint8_t)((c->reg[0] & 0x1f) | (d & 7) << 5);
	else if ((d & 0xe0) == 0x60) c->reg[0] = (uint8_t)((c->reg[0] & 0xe0) | (d & 0x1f));
	else if (d == 0x10 || d == 0x11 || d == 0x13 || d == 0x20 || d == 0x21 || d == 0x23) {
		c->reg[1] = d;
		c->reg[2] = 1;
		c->t = b->avr->cycle + secs(b, bh_time(c));
	}
}

// ---- BME280: r8 the registers by their address; the BMP280 is the same without the humidity
// the calibration words of this one (every sensor has its own; these are the numbers of the makers' worked example, and usual ones for the humidity)
static const int16_t BT[3] = { 27504, 26435, -1000 };
static const int BP[9] = { 36477, -10685, 3024, 2855, 140, -7, 15500, -14600, 6000 };
static const int BH[6] = { 75, 370, 0, 313, 50, 30 };

// the data sheet's formulas (its appendix, in floating point): from the raw numbers to degrees, pascals and percent
static double bme_t(double adc, double * fine) {
	double v1 = (adc / 16384.0 - BT[0] / 1024.0) * BT[1], v2 = adc / 131072.0 - BT[0] / 8192.0;
	*fine = v1 + v2 * v2 * BT[2];
	return *fine / 5120.0;
}

static double bme_p(double adc, double fine) {
	double v1 = fine / 2.0 - 64000.0, v2 = v1 * v1 * BP[5] / 32768.0 + v1 * BP[4] * 2.0;
	v2 = v2 / 4.0 + BP[3] * 65536.0;
	v1 = (BP[2] * v1 * v1 / 524288.0 + BP[1] * v1) / 524288.0;
	v1 = (1.0 + v1 / 32768.0) * BP[0];
	double p = (1048576.0 - adc - v2 / 4096.0) * 6250.0 / v1;
	return p + (BP[8] * p * p / 2147483648.0 + p * BP[7] / 32768.0 + BP[6]) / 16.0;
}

static double bme_h(double adc, double fine) {
	double h = fine - 76800.0;
	h = (adc - (BH[3] * 64.0 + BH[4] / 16384.0 * h)) * (BH[1] / 65536.0 * (1.0 + BH[5] / 67108864.0 * h * (1.0 + BH[2] / 67108864.0 * h)));
	return h * (1.0 - BH[0] * h / 524288.0);
}

// the raw number that comes out as `want` (the formulas rise or fall all the way)
static uint32_t bme_raw(int which, double want, double fine, uint32_t top) {
	uint32_t lo = 0, hi = top;
	double f;
	int down = which == 1;
	while (lo < hi) {
		uint32_t m = (lo + hi) / 2;
		double y = which == 0 ? bme_t(m, &f) : which == 1 ? bme_p(m, fine) : bme_h(m, fine);
		if ((y < want) != down) lo = m + 1;
		else hi = m;
	}
	return lo;
}

static void put20(uint8_t * r, uint32_t v) { r[0] = (uint8_t)(v >> 12); r[1] = (uint8_t)(v >> 4); r[2] = (uint8_t)(v << 4); }

static int osrs(int bits) { return bits == 0 ? 0 : bits > 5 ? 16 : 1 << (bits - 1); }

static double bme_time(chip_t * c) {
	int m = c->r8[0xf4], h = osrs(c->reg[0] & 7), p = osrs((m >> 2) & 7), t = osrs(m >> 5);
	return 1e-3 * (1 + 2 * t + (p ? 2 * p + 0.5 : 0) + (h ? 2 * h + 0.5 : 0));
}

static void bme_run(chips_t * b, chip_t * c) {
	static const double SB[2][8] = { { 0.5e-3, 62.5e-3, 125e-3, 250e-3, 500e-3, 1, 10e-3, 20e-3 }, { 0.5e-3, 62.5e-3, 125e-3, 250e-3, 500e-3, 1, 2, 4 } };
	int bmp = c->kind == CHIP_BMP280;
	int mode = c->r8[0xf4] & 3;
	c->r8[0xf3] = 0;
	if (!mode) return;
	double t_m = bme_time(c);
	if (b->avr->cycle < c->t) {
		// measuring: the last part of the wait
		if (c->t - b->avr->cycle <= secs(b, t_m)) c->r8[0xf3] = 0x08;
		return;
	}
	double fine;
	uint32_t raw = bme_raw(0, c->in[0], 0, 0xfffff);
	bme_t(raw, &fine);
	put20(c->r8 + 0xfa, (c->r8[0xf4] >> 5) ? raw : 0x80000);
	put20(c->r8 + 0xf7, (c->r8[0xf4] & 0x1c) ? bme_raw(1, c->in[2], fine, 0xfffff) : 0x80000);
	if (!bmp) {
		uint32_t h = (c->reg[0] & 7) ? bme_raw(2, c->in[1], fine, 0xffff) : 0x8000;
		c->r8[0xfd] = (uint8_t)(h >> 8);
		c->r8[0xfe] = (uint8_t)h;
	}
	if (mode != 3) { c->r8[0xf4] &= (uint8_t)~3; return; } // forced: once
	uint64_t per = secs(b, t_m + SB[bmp][c->r8[0xf5] >> 5]) + 1;
	while (c->t <= b->avr->cycle) c->t += per;
}

static void bme_write(chips_t * b, chip_t * c, uint8_t d) {
	// the register and its value, in pairs
	if (c->got % 2 == 0) { c->ptr = d; return; }
	switch (c->ptr) {
	case 0xe0: if (d == 0xb6) sensors_reset(b, c); break;
	case 0xf2: if (c->kind == CHIP_BME280) c->r8[0xf2] = d & 7; break;
	case 0xf4:
		c->r8[0xf4] = d;
		c->reg[0] = c->r8[0xf2]; // the humidity's setting counts from here
		c->t = b->avr->cycle + secs(b, bme_time(c));
		break;
	case 0xf5: c->r8[0xf5] = d & 0xfd; break;
	}
}

static void bme_reset(chip_t * c) {
	memset(c->r8, 0, sizeof c->r8);
	c->reg[0] = 0;
	c->r8[0xd0] = c->kind == CHIP_BMP280 ? 0x58 : 0x60;
	c->r8[0xf7] = c->r8[0xfa] = 0x80;
	for (int i = 0; i < 12; i++) {
		int v = i < 3 ? BT[i] : BP[i - 3];
		c->r8[0x88 + 2 * i] = (uint8_t)v;
		c->r8[0x89 + 2 * i] = (uint8_t)((unsigned)v >> 8);
	}
	if (c->kind == CHIP_BMP280) return;
	c->r8[0xfd] = 0x80;
	c->r8[0xa1] = (uint8_t)BH[0];
	c->r8[0xe1] = (uint8_t)BH[1];
	c->r8[0xe2] = (uint8_t)(BH[1] >> 8);
	c->r8[0xe3] = (uint8_t)BH[2];
	c->r8[0xe4] = (uint8_t)(BH[3] >> 4);
	c->r8[0xe5] = (uint8_t)((BH[3] & 15) | (BH[4] & 15) << 4);
	c->r8[0xe6] = (uint8_t)(BH[4] >> 4);
	c->r8[0xe7] = (uint8_t)BH[5];
}

// ---- PCA9685: r8 the registers by their address
static void pca_write(chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d; return; }
	int a = c->ptr;
	if (c->r8[0] & 0x20) c->ptr = (uint8_t)(a == 0x45 ? 0 : a + 1);
	if (a >= 0xfa && a <= 0xfd) {
		for (int k = 0; k < 16; k++) c->r8[6 + 4 * k + (a - 0xfa)] = d; // all sixteen
	} else if (a == 0xfe) {
		if (c->r8[0] & 0x10) c->r8[a] = d < 3 ? 3 : d; // only asleep
	} else if (a == 0) c->r8[0] = d & 0x7f;
	else if (a == 1) c->r8[1] = d & 0x1f;
	else if (a <= 0x45) c->r8[a] = d;
}

static uint8_t pca_read(chip_t * c) {
	int a = c->ptr;
	if (c->r8[0] & 0x20) c->ptr = (uint8_t)(a == 0x45 ? 0 : a + 1);
	return a >= 0xfa && a <= 0xfd ? 0 : c->r8[a];
}

// ---- TMP102: w16 0 temperature, 1 configuration (without OS and AL), 2 TLOW, 3 THIGH; irq[0] past THIGH (what AL tells), `alert` the pin
static int16_t tmp_count(uint16_t v, int wide) { return (int16_t)((int16_t)(v & (wide ? 0xfff8 : 0xfff0)) >> (wide ? 3 : 4)); }

static double tmp_period(chip_t * c) {
	static const double S[4] = { 4, 1, 0.25, 0.125 };
	return S[(c->w16[1] >> 6) & 3];
}

static void tmp_run(chips_t * b, chip_t * c) {
	static const int FAULTS[4] = { 1, 2, 4, 6 };
	if (!c->busy || b->avr->cycle < c->t) return;
	int wide = c->w16[1] & 0x10;
	double t = floor(c->in[0] * 16 + 0.5), top = wide ? 2400 : 2047;
	t = t > top ? top : t < -880 ? -880 : t; // (128 degrees are too many for twelve bits; 150 and -55 are where it stops working)
	int now = (int)t;
	c->w16[0] = wide ? (uint16_t)(now * 8 | 1) : (uint16_t)(now * 16);
	int cross = c->irq[0] ? now < tmp_count(c->w16[2], wide) : now >= tmp_count(c->w16[3], wide);
	c->hits = cross ? c->hits + 1 : 0;
	if (c->hits >= FAULTS[(c->w16[1] >> 11) & 3]) {
		c->hits = 0;
		c->irq[0] = !c->irq[0];
		c->alert = (c->w16[1] & 0x0200) ? 1 : c->irq[0];
	}
	if (c->w16[1] & 0x0100) { c->busy = 0; return; } // shut down once it is through
	uint64_t per = secs(b, tmp_period(c));
	while (c->t <= b->avr->cycle) c->t += per;
}

static void tmp_write(chips_t * b, chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d & 3; return; }
	if (c->got > 2 || c->ptr == 0) return;
	// byte by byte
	uint16_t was = c->w16[c->ptr];
	uint16_t v = c->got == 1 ? (uint16_t)(d << 8 | (was & 0xff)) : (uint16_t)((was & 0xff00) | d);
	if (c->ptr > 1) { c->w16[c->ptr] = v; return; }
	int once = c->got == 1 && (d & 0x80);
	c->w16[1] = (uint16_t)((v & 0x1fd0) | 0x6000);
	if ((v & 0x0100) && (c->w16[1] & 0x0200)) c->alert = 0;
	if (v & 0x0100) {
		if (once && !c->busy) { c->busy = 1; c->t = b->avr->cycle + secs(b, 0.010); }
	} else if (!c->busy) {
		c->busy = 1;
		c->t = b->avr->cycle + secs(b, 0.010);
	} else if ((was ^ v) & 0x00c0) c->t = b->avr->cycle + secs(b, tmp_period(c));
}

static uint8_t tmp_read(chip_t * c, int k) {
	if (c->w16[1] & 0x0200) c->alert = 0;
	if (c->ptr != 1) return word_read(c->w16[c->ptr], k);
	// OS reads 1 while it is shut down and through; AL follows the comparator, the way POL turns it
	int off = (c->w16[1] & 0x0100) && !c->busy, al = (c->w16[1] & 0x0400) ? c->irq[0] : !c->irq[0];
	return word_read((uint16_t)(c->w16[1] | (off ? 0x8000 : 0) | (al ? 0x20 : 0)), k);
}

// ---- MCP3421: reg[0] the configuration (without RDY), w16 0 and 1 the result's 32 bits, `ready` a result not read yet
static double delta_time(chip_t * c) {
	static const double S[4] = { 1 / 240.0, 1 / 60.0, 1 / 15.0, 1 / 3.75 };
	return S[(c->reg[0] >> 2) & 3];
}

static void delta_run(chips_t * b, chip_t * c) {
	if (!c->busy || b->avr->cycle < c->t) return;
	int bits = 12 + 2 * ((c->reg[0] >> 2) & 3), top = 1 << (bits - 1);
	double x = floor(c->in[0] * (1 << (c->reg[0] & 3)) / 2.048 * top + 0.5);
	int32_t v = x > top - 1 ? top - 1 : x < -top ? -top : (int32_t)x;
	c->w16[0] = (uint16_t)((uint32_t)v >> 16);
	c->w16[1] = (uint16_t)v;
	c->ready = 1;
	if (!(c->reg[0] & 0x10)) { c->busy = 0; return; } // once
	uint64_t per = secs(b, delta_time(c)) + 1;
	while (c->t <= b->avr->cycle) c->t += per;
}

static void delta_write(chips_t * b, chip_t * c, uint8_t d) {
	c->reg[0] = d & 0x7f;
	// a conversion begins anew; one at a time only when RDY is written
	c->busy = (d & 0x10) || (d & 0x80);
	if (c->busy) { c->ready = 0; c->t = b->avr->cycle + secs(b, delta_time(c)); }
}

static uint8_t delta_read(chip_t * c, int k) {
	int n = ((c->reg[0] >> 2) & 3) == 3 ? 3 : 2;
	if (k >= n) {
		// the configuration, again and again: the result is new (0) until it has been read
		uint8_t v = (uint8_t)(c->reg[0] | (c->ready ? 0 : 0x80));
		c->ready = 0;
		return v;
	}
	uint32_t v = (uint32_t)c->w16[0] << 16 | c->w16[1];
	return (uint8_t)(v >> (8 * (n - 1 - k)));
}

// ---- TMP117: w16 0 temperature, 1 configuration (its flags in it), 2 high limit, 3 low limit, 7 offset (their registers' numbers)
enum { T_HIGH = 0x8000, T_LOW = 0x4000, T_READY = 0x2000 };

static double precise_time(chip_t * c, int first) {
	static const double CYCLE[8] = { 0, 0.125, 0.25, 0.5, 1, 4, 8, 16 }, TAKES[4] = { 0.0155, 0.125, 0.5, 1 };
	double takes = TAKES[(c->w16[1] >> 5) & 3], cycle = CYCLE[(c->w16[1] >> 7) & 7];
	return first || cycle < takes ? takes : cycle;
}

static void precise_run(chips_t * b, chip_t * c) {
	if (!c->busy || b->avr->cycle < c->t) return;
	double t = c->in[0] < -55 ? -55 : c->in[0] > 150 ? 150 : c->in[0];
	int16_t now = word(t * 128 + (int16_t)c->w16[7]);
	c->w16[0] = (uint16_t)now;
	c->w16[1] |= T_READY;
	int16_t high = (int16_t)c->w16[2], low = (int16_t)c->w16[3];
	if (now > high) c->w16[1] |= T_HIGH;
	if (c->w16[1] & 0x10) { if (now < low) c->w16[1] &= (uint16_t)~T_HIGH; } // therm mode: a thermostat between the two
	else if (now < low) c->w16[1] |= T_LOW;
	if ((c->w16[1] & 0x0c00) == 0x0c00) { c->busy = 0; c->w16[1] ^= 0x0800; return; } // once, and shut down
	uint64_t per = secs(b, precise_time(c, 0));
	while (c->t <= b->avr->cycle) c->t += per;
}

static void precise_write(chips_t * b, chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d; return; }
	if (c->got == 1) { c->hi = d; return; }
	if (c->got > 2) return;
	uint16_t v = (uint16_t)(c->hi << 8 | d);
	if (c->ptr == 2 || c->ptr == 3 || c->ptr == 7) c->w16[c->ptr] = v;
	if (c->ptr != 1) return;
	if (v & 2) { sensors_reset(b, c); return; }
	if ((v & 0x0c00) == 0x0800) v &= (uint16_t)~0x0800; // (continuous too, and reads so)
	c->w16[1] = (uint16_t)((c->w16[1] & 0xf000) | (v & 0x0ffc));
	c->busy = (v & 0x0c00) != 0x0400;
	c->t = b->avr->cycle + secs(b, precise_time(c, 1));
}

static uint8_t precise_read(chip_t * c, int k) {
	uint16_t v = c->ptr <= 3 || c->ptr == 7 ? c->w16[c->ptr] : c->ptr == 15 ? 0x0117 : 0;
	uint8_t out = word_read(v, k);
	// reading the result or the configuration takes "ready" away, the configuration the alerts too (not in therm mode)
	if (k == 1 && c->ptr <= 1) c->w16[1] &= (uint16_t)~(c->ptr == 0 ? T_READY : (c->w16[1] & 0x10) ? T_READY : T_READY | T_HIGH | T_LOW);
	return out;
}

// ---- MCP9808: w16 the registers by their numbers (1 configuration, 2 upper, 3 lower, 4 critical, 5 the temperature), reg[0] the resolution;
// irq[0] above the upper limit, irq[1] below the lower one, hits above the critical one, `alert` the interrupt not cleared yet
static int nine_limit(uint16_t v) { return (int)(v & 0x0ffc) - ((v & 0x1000) ? 4096 : 0); } // in sixteenths

static int nine_on(chip_t * c) {
	if (!(c->w16[1] & 8)) return 0;
	int window = !(c->w16[1] & 4);
	return c->hits || ((c->w16[1] & 1) ? c->alert : window && (c->irq[0] || c->irq[1]));
}

static double nine_time(chip_t * c) {
	static const double S[4] = { 0.030, 0.065, 0.130, 0.250 };
	return S[c->reg[0] & 3];
}

static void nine_run(chips_t * b, chip_t * c) {
	static const int HYST[4] = { 0, 24, 48, 96 };
	if (!c->busy || b->avr->cycle < c->t) return;
	uint64_t per = secs(b, nine_time(c));
	while (c->t <= b->avr->cycle) c->t += per;
	double t = c->in[0] < -40 ? -40 : c->in[0] > 125 ? 125 : c->in[0];
	int step = 8 >> (c->reg[0] & 3), now = (int)floor(t * 16 / step + 0.5) * step, h = HYST[(c->w16[1] >> 9) & 3];
	int up = nine_limit(c->w16[2]), lo = nine_limit(c->w16[3]), cr = nine_limit(c->w16[4]);
	c->w16[5] = (uint16_t)((now & 0x1fff) | (now >= cr ? 0x8000 : 0) | (now > up ? 0x4000 : 0) | (now < lo ? 0x2000 : 0));
	int above = c->irq[0] ? now > up - h : now > up, below = c->irq[1] ? now < lo : now < lo - h;
	if ((above != c->irq[0] || below != c->irq[1]) && !(c->w16[1] & 4)) c->alert = 1;
	c->irq[0] = above;
	c->irq[1] = below;
	c->hits = c->hits ? now >= cr - h : now >= cr;
}

static void nine_write(chips_t * b, chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d & 15; return; }
	if (c->ptr == 8) { if (c->got == 1) c->reg[0] = d & 3; return; }
	if (c->got == 1) { c->hi = d; return; }
	if (c->got > 2) return;
	uint16_t v = (uint16_t)(c->hi << 8 | d), was = c->w16[1];
	int locked = was & 0x00c0;
	if (c->ptr == 1) {
		if (v & 0x20) c->alert = 0; // the interrupt is cleared
		// the locks stay; locked, only the shutdown can be ended
		uint16_t now = locked ? (uint16_t)((was & (v | ~0x0100)) | (v & 0x00c0)) : v & 0x07cf;
		c->w16[1] = now;
		if ((now ^ was) & 0x0100) { c->busy = !(now & 0x0100); c->t = b->avr->cycle + secs(b, nine_time(c)); }
	} else if ((c->ptr == 2 || c->ptr == 3) && !(was & 0x40)) c->w16[c->ptr] = v & 0x1ffc;
	else if (c->ptr == 4 && !(was & 0x80)) c->w16[4] = v & 0x1ffc;
}

static uint8_t nine_read(chip_t * c, int k) {
	if (c->ptr == 8) return c->reg[0];
	uint16_t v = c->ptr == 6 ? 0x0054 : c->ptr == 7 ? 0x0400 : c->ptr == 0 ? 0x001f : c->ptr < 6 ? c->w16[c->ptr] : 0;
	if (c->ptr == 1 && nine_on(c)) v |= 0x10;
	return word_read(v, k);
}

// ---- VEML7700: w16 the registers by their numbers (0 configuration, 1 and 2 the window, 3 power saving, 4 the light, 5 the white channel, 6
// the interrupts), the low byte first
static double veml_it(chip_t * c) {
	switch ((c->w16[0] >> 6) & 15) {
	case 12: return 0.025;
	case 8: return 0.05;
	case 1: return 0.2;
	case 2: return 0.4;
	case 3: return 0.8;
	default: return 0.1;
	}
}

static double veml_period(chip_t * c) { return veml_it(c) + ((c->w16[3] & 1) ? 0.5 * (1 << ((c->w16[3] >> 1) & 3)) : 0); }

static void veml_run(chips_t * b, chip_t * c) {
	static const double GAIN[4] = { 1, 2, 0.125, 0.25 };
	if (!c->busy || b->avr->cycle < c->t) return;
	uint64_t per = secs(b, veml_period(c));
	while (c->t <= b->avr->cycle) c->t += per;
	// 0.0042 lux a count at a gain of 2 and 800 ms
	double n = c->in[0] / 0.0042 * GAIN[(c->w16[0] >> 11) & 3] / 2 * veml_it(c) / 0.8;
	c->w16[4] = c->w16[5] = (uint16_t)(n < 0 ? 0 : n > 65535 ? 65535 : n + 0.01);
	if (!(c->w16[0] & 2)) return;
	int side = c->w16[4] > c->w16[1] ? 1 : c->w16[4] < c->w16[2] ? 2 : 0;
	c->hits = side && side == c->irq[0] ? c->hits + 1 : side != 0;
	c->irq[0] = side;
	if (side && c->hits >= 1 << ((c->w16[0] >> 4) & 3)) c->w16[6] |= side == 1 ? 0x4000 : 0x8000;
}

static void veml_write(chips_t * b, chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d & 7; return; }
	if (c->got == 1) { c->hi = d; return; }
	if (c->got > 2 || c->ptr > 3) return;
	c->w16[c->ptr] = (uint16_t)(d << 8 | c->hi);
	if (c->ptr) return;
	c->busy = !(c->w16[0] & 1);
	c->hits = c->irq[0] = 0;
	c->t = b->avr->cycle + secs(b, 0.0025 + veml_it(c)); // (2.5 ms to wake up)
}

static uint8_t veml_read(chip_t * c, int k) {
	uint16_t v = c->ptr == 7 ? 0xc481 : c->w16[c->ptr];
	if (k == 1 && c->ptr == 6) c->w16[6] = 0;
	return word_read(v, k + 1);
}

// ---- all of them
void sensors_reset(chips_t * b, chip_t * c) {
	c->ptr = 0;
	c->busy = c->alert = c->hits = c->ready = 0;
	memset(c->w16, 0, sizeof c->w16);
	switch (c->kind) {
	case CHIP_INA219: c->w16[0] = 0x399f; ina_start(b, c); break;
	case CHIP_INA226: c->w16[0] = 0x4127; ina_start(b, c); break;
	case CHIP_LM75: c->reg[0] = 0; c->w16[2] = 75 << 8; c->w16[3] = 80 << 8; c->t = b->avr->cycle + secs(b, 0.1); break;
	case CHIP_TMP102:
		c->w16[1] = 0x6080; c->w16[2] = 75 << 8; c->w16[3] = 80 << 8;
		c->irq[0] = 0; c->busy = 1; c->t = b->avr->cycle + secs(b, 0.010);
		break;
	case CHIP_MCP3421: c->reg[0] = 0x10; c->busy = 1; c->t = b->avr->cycle + secs(b, delta_time(c)); break;
	case CHIP_BH1750: c->reg[0] = 69; c->reg[1] = c->reg[2] = 0; break;
	case CHIP_BME280: case CHIP_BMP280: bme_reset(c); break;
	case CHIP_TMP117:
		c->w16[0] = 0x8000; c->w16[1] = 0x0220; c->w16[2] = 0x6000; c->w16[3] = 0x8000;
		c->busy = 1; c->t = b->avr->cycle + secs(b, precise_time(c, 1));
		break;
	case CHIP_MCP9808:
		c->reg[0] = 3; c->irq[0] = c->irq[1] = 0;
		c->busy = 1; c->t = b->avr->cycle + secs(b, nine_time(c));
		break;
	case CHIP_VEML7700: c->w16[0] = 1; c->irq[0] = 0; break; // shut down until it is told
	case CHIP_PCA9685:
		memset(c->r8, 0, sizeof c->r8);
		c->r8[0] = 0x11; c->r8[1] = 0x04; c->r8[2] = 0xe2; c->r8[3] = 0xe4; c->r8[4] = 0xe8; c->r8[5] = 0xe0; c->r8[0xfe] = 0x1e;
		for (int k = 0; k < 16; k++) c->r8[9 + 4 * k] = 0x10; // fully off
		break;
	}
}

void sensors_run(chips_t * b, chip_t * c) {
	switch (c->kind) {
	case CHIP_INA219: case CHIP_INA226: ina_run(b, c); break;
	case CHIP_LM75: lm75_run(b, c); break;
	case CHIP_TMP102: tmp_run(b, c); break;
	case CHIP_MCP3421: delta_run(b, c); break;
	case CHIP_BH1750: bh_run(b, c); break;
	case CHIP_BME280: case CHIP_BMP280: bme_run(b, c); break;
	case CHIP_TMP117: precise_run(b, c); break;
	case CHIP_MCP9808: nine_run(b, c); break;
	case CHIP_VEML7700: veml_run(b, c); break;
	}
}

void sensors_write(chips_t * b, chip_t * c, uint8_t d) {
	switch (c->kind) {
	case CHIP_INA219: case CHIP_INA226: ina_write(b, c, d); break;
	case CHIP_LM75: lm75_write(c, d); break;
	case CHIP_TMP102: tmp_write(b, c, d); break;
	case CHIP_MCP3421: delta_write(b, c, d); break;
	case CHIP_BH1750: bh_write(b, c, d); break;
	case CHIP_BME280: case CHIP_BMP280: bme_write(b, c, d); break;
	case CHIP_TMP117: precise_write(b, c, d); break;
	case CHIP_MCP9808: nine_write(b, c, d); break;
	case CHIP_VEML7700: veml_write(b, c, d); break;
	case CHIP_PCA9685: pca_write(c, d); break;
	}
}

uint8_t sensors_read(chip_t * c) {
	switch (c->kind) {
	case CHIP_INA219: case CHIP_INA226: return ina_read(c, c->got);
	case CHIP_LM75: return lm75_read(c, c->got);
	case CHIP_TMP102: return tmp_read(c, c->got);
	case CHIP_MCP3421: return delta_read(c, c->got);
	case CHIP_BH1750: return word_read(c->w16[0], c->got);
	case CHIP_BME280: case CHIP_BMP280: return c->r8[c->ptr++];
	case CHIP_TMP117: return precise_read(c, c->got);
	case CHIP_MCP9808: return nine_read(c, c->got);
	case CHIP_VEML7700: return veml_read(c, c->got);
	default: return pca_read(c);
	}
}

void sensors_out(chip_t * c, double * out) {
	switch (c->kind) {
	case CHIP_INA226: out[0] = (c->w16[6] & 2) ? !c->alert : c->alert; break; // APOL
	case CHIP_LM75: out[0] = (c->reg[0] & 4) ? !c->alert : c->alert; break;
	case CHIP_TMP117: {
		// the alerts, or "ready"; POL turns it round
		int on = (c->w16[1] & 4) ? (c->w16[1] & T_READY) != 0 : (c->w16[1] & (T_HIGH | T_LOW)) != 0;
		out[0] = (c->w16[1] & 8) ? !on : on;
		break;
	}
	case CHIP_MCP9808: out[0] = (c->w16[1] & 2) ? !nine_on(c) : nine_on(c); break;
	case CHIP_TMP102: out[0] = (c->w16[1] & 0x0400) ? !c->alert : c->alert; break;
	case CHIP_PCA9685:
		for (int k = 0; k < 16; k++) {
			const uint8_t * r = c->r8 + 6 + 4 * k;
			int on = (r[1] & 15) << 8 | r[0], off = (r[3] & 15) << 8 | r[2];
			double d = (r[3] & 0x10) ? 0 : (r[1] & 0x10) ? 1 : ((off - on) & 4095) / 4096.0;
			if (c->r8[0] & 0x10) d = 0; // asleep
			out[k] = (c->r8[1] & 0x10) ? 1 - d : d;
		}
		out[16] = 25e6 / 4096.0 / (c->r8[0xfe] + 1);
		out[17] = (c->r8[1] >> 2) & 1;
		break;
	}
}
