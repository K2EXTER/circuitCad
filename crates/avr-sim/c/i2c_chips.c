// The register parts on the I2C bus: see i2c_chips.h. From the data sheets: Microchip MCP4725 (DS22039D, sections 5 and 6), TI ADS1115
// (SBAS444E, section 8.1), Microchip MCP23017 (DS20001952C, section 3), Maxim DS1307 (the edition of 100101) and DS3231 (19-5170 Rev 8),
// TI ADS1015 (SBAS473F, section 8.1), Microchip MCP23008 (DS21919E, section 1.6).
#include <string.h>
#include "i2c_chips.h"

static uint64_t secs(chips_t * b, double s) { return (uint64_t)(s * b->avr->frequency); }

// ---- MCP4725
static void dac_reset(chip_t * c) {
	c->pd = (c->mem[0] >> 5) & 3;
	c->dac = (uint16_t)((c->mem[0] & 0x0f) << 8 | c->mem[1]);
	c->busy = 0;
	c->por = 1;
}

static void dac_write(chips_t * b, chip_t * c, uint8_t d) {
	int k = c->got;
	if (k == 0) c->ptr = d;
	if ((c->ptr & 0xc0) == 0) {
		// fast mode: two bytes, again and again
		if (k % 2 == 0) c->hi = d;
		else if (!c->busy) { c->pd = (c->hi >> 4) & 3; c->dac = (uint16_t)((c->hi & 0x0f) << 8 | d); }
		return;
	}
	if (k == 0) return;
	if (k % 2 == 1) { c->hi = d; return; }
	uint8_t cmd = c->ptr;
	if (c->busy) return; // while the EEPROM is written, new commands are ignored
	c->pd = (cmd >> 1) & 3;
	c->dac = (uint16_t)(c->hi << 4 | d >> 4);
	if ((cmd & 0xe0) == 0x60) {
		c->mem[0] = (uint8_t)(c->pd << 5 | c->dac >> 8);
		c->mem[1] = (uint8_t)c->dac;
		c->writes++;
		c->busy = 1;
		c->t = b->avr->cycle + secs(b, 0.025);
	}
}

static uint8_t dac_read(chip_t * c, int k) {
	switch (k % 5) {
	case 0: return (uint8_t)((c->busy ? 0 : 0x80) | (c->por ? 0x40 : 0) | c->pd << 1);
	case 1: return (uint8_t)(c->dac >> 4);
	case 2: return (uint8_t)(c->dac << 4);
	case 3: return c->mem[0];
	default: return c->mem[1];
	}
}

// ---- ADS1115, and the ADS1015: twelve bits at the top of the same sixteen, and quicker
static const double SPS[2][8] = { { 8, 16, 32, 64, 128, 250, 475, 860 }, { 128, 250, 490, 920, 1600, 2400, 3300, 3300 } };
static const double FSR[8] = { 6.144, 4.096, 2.048, 1.024, 0.512, 0.256, 0.256, 0.256 };

static void adc_convert(chip_t * c) {
	static const int P[8] = { 0, 0, 1, 2, 0, 1, 2, 3 }, N[8] = { 1, 3, 3, 3, -1, -1, -1, -1 };
	uint16_t cfg = c->w[1];
	int mux = (cfg >> 12) & 7;
	double v[4];
	// (the inputs' protection diodes: from 0.3 V below ground to 0.3 V above the supply)
	for (int i = 0; i < 4; i++) v[i] = c->in[i] < -0.3 ? -0.3 : c->in[i] > c->in[4] + 0.3 ? c->in[4] + 0.3 : c->in[i];
	double x = (v[P[mux]] - (N[mux] < 0 ? 0 : v[N[mux]])) / FSR[(cfg >> 9) & 7] * 32768.0;
	if (c->kind == CHIP_ADS1015) x = (x < 0 ? -(double)(long)(-x / 16 + 0.5) : (double)(long)(x / 16 + 0.5)) * 16;
	double top = c->kind == CHIP_ADS1015 ? 32752 : 32767;
	x = x < -32768 ? -32768 : x > top ? top : x;
	int16_t r = (int16_t)(x < 0 ? x - 0.5 : x + 0.5);
	c->w[0] = (uint16_t)r;
	// the comparator (COMP_QUE = 11: off)
	int que = cfg & 3, hi = (int16_t)c->w[3], lo = (int16_t)c->w[2];
	if (que == 3) { c->alert = 0; c->hits = 0; return; }
	if (hi < 0 && lo >= 0) { c->alert = 1; return; } // the pin as "conversion ready"
	int over = (cfg & 0x10) ? (r > hi || r < lo) : r > hi;
	int back = (cfg & 0x10) ? !over : r < lo;
	c->hits = over ? c->hits + 1 : 0;
	if (c->hits >= (1 << que)) c->alert = 1;
	else if (back && !(cfg & 4)) c->alert = 0;
}

static void adc_run(chips_t * b, chip_t * c) {
	if (!c->busy || b->avr->cycle < c->t) return;
	adc_convert(c);
	if (c->w[1] & 0x0100) { c->busy = 0; return; }
	uint64_t per = secs(b, 1.0 / SPS[c->kind == CHIP_ADS1015][(c->w[1] >> 5) & 7]);
	while (c->t <= b->avr->cycle) c->t += per;
}

static void adc_write(chips_t * b, chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d & 3; return; }
	if (c->got == 1) { c->hi = d; return; }
	if (c->got > 2) return;
	uint16_t v = (uint16_t)(c->hi << 8 | d);
	if (c->ptr == 0) return; // the conversion register is read only
	c->w[c->ptr] = v;
	if (c->ptr != 1) return;
	int single = v & 0x0100;
	if ((single && (v & 0x8000) && !c->busy) || !single) {
		c->busy = 1;
		if ((c->w[3] & 0x8000) && !(c->w[2] & 0x8000)) c->alert = 0;
		c->t = b->avr->cycle + secs(b, 25e-6 + 1.0 / SPS[c->kind == CHIP_ADS1015][(v >> 5) & 7]);
	}
}

static uint8_t adc_read(chip_t * c, int k) {
	uint16_t v = c->w[c->ptr];
	if (c->ptr == 1) v = (uint16_t)((v & 0x7fff) | (c->busy ? 0 : 0x8000));
	if (c->ptr == 0 && k == 0 && (c->w[1] & 4)) c->alert = 0;
	return k % 2 ? (uint8_t)v : (uint8_t)(v >> 8);
}

// ---- MCP23017: the registers in the order of BANK = 0 (port A even, port B odd); the MCP23008 has port A only, its eleven registers at 0 to 10
enum { IODIR = 0, IPOL = 2, GPINTEN = 4, DEFVAL = 6, INTCON = 8, IOCON = 10, GPPU = 12, INTF = 14, INTCAP = 16, GPIO = 18, OLAT = 20 };

static uint8_t port_pins(chip_t * c, int p) {
	uint8_t v = 0;
	for (int i = 0; i < 8; i++) v |= (uint8_t)((c->in[8 * p + i] > 0.5) << i);
	// an output reads what it drives
	return (uint8_t)((v & c->reg[IODIR + p]) | (c->reg[OLAT + p] & ~c->reg[IODIR + p]));
}

static uint8_t port_read(chip_t * c, int p) { return (uint8_t)(port_pins(c, p) ^ (c->reg[IPOL + p] & c->reg[IODIR + p])); }

static void port_reset(chip_t * c) {
	memset(c->reg, 0, sizeof c->reg);
	c->reg[IODIR] = c->reg[IODIR + 1] = 0xff;
	c->irq[0] = c->irq[1] = 0;
	c->seen[0] = port_pins(c, 0);
	c->seen[1] = port_pins(c, 1);
	c->ptr = 0;
}

static void port_run(chip_t * c) {
	if (c->in[16] <= 0.5) { port_reset(c); return; } // RESET held low
	for (int p = 0; p < 2; p++) {
		uint8_t now = port_pins(c, p), en = c->reg[GPINTEN + p] & c->reg[IODIR + p];
		uint8_t ref = (uint8_t)((c->reg[DEFVAL + p] & c->reg[INTCON + p]) | (c->seen[p] & ~c->reg[INTCON + p]));
		uint8_t hit = (uint8_t)((now ^ ref) & en);
		if (hit && !c->irq[p]) {
			c->irq[p] = 1;
			c->reg[INTF + p] = hit;
			c->reg[INTCAP + p] = port_read(c, p);
		}
		c->seen[p] = now;
	}
}

// the register at an address, for either order (IOCON.BANK); -1: none there
static int port_reg(chip_t * c, uint8_t a) {
	if (c->kind == CHIP_MCP23008) return a <= 0x0a ? 2 * a : -1;
	if (!(c->reg[IOCON] & 0x80)) return a <= 0x15 ? a : -1;
	return (a & 0x0f) <= 0x0a && a <= 0x1a ? (a & 0x0f) * 2 + (a >> 4) : -1;
}

static void port_next(chip_t * c) {
	if (c->kind == CHIP_MCP23008) {
		if (!(c->reg[IOCON] & 0x20)) c->ptr = c->ptr >= 0x0a ? 0 : c->ptr + 1;
		return;
	}
	if (c->reg[IOCON] & 0x20) {
		// byte mode: the pointer stays, or goes back and forth between the two ports' registers with BANK = 0
		if (!(c->reg[IOCON] & 0x80)) c->ptr ^= 1;
		return;
	}
	c->ptr++;
	if (!(c->reg[IOCON] & 0x80) && c->ptr > 0x15) c->ptr = 0;
	if ((c->reg[IOCON] & 0x80) && c->ptr > 0x1a) c->ptr = 0;
}

static void port_write(chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = d; return; }
	int r = port_reg(c, c->ptr);
	port_next(c);
	if (r < 0) return;
	int kind = r & ~1, p = r & 1;
	switch (kind) {
	case INTF: case INTCAP: return; // read only
	case IOCON: c->reg[IOCON] = c->reg[IOCON + 1] = d & (c->kind == CHIP_MCP23008 ? 0x3e : 0xfe); return;
	case GPIO: c->reg[OLAT + p] = d; break;
	case GPPU:
		// a pull-up just switched on lifts its pin at once: high until the circuit is next looked at (within a millisecond)
		for (int i = 0; i < 8; i++)
			if ((d & ~c->reg[r]) >> i & 1) c->in[8 * p + i] = 1;
		c->reg[r] = d;
		break;
	default: c->reg[r] = d; break;
	}
	if (kind == GPINTEN || kind == IODIR) c->seen[p] = port_pins(c, p);
}

static uint8_t port_reads(chip_t * c) {
	int r = port_reg(c, c->ptr);
	port_next(c);
	if (r < 0) return 0;
	int kind = r & ~1, p = r & 1;
	uint8_t v = kind == GPIO ? port_read(c, p) : c->reg[r];
	if (kind == GPIO || kind == INTCAP) { c->irq[p] = 0; c->reg[INTF + p] = 0; }
	return v;
}

// ---- the clocks
static int bcd(uint8_t x) { return (x >> 4) * 10 + (x & 15); }
static uint8_t to_bcd(int x) { return (uint8_t)(x / 10 << 4 | x % 10); }

// the hour register in 0..23, and back in the way (12 or 24 hours) the register is set
static int hour_of(uint8_t h) { return (h & 0x40) ? bcd(h & 0x1f) % 12 + ((h & 0x20) ? 12 : 0) : bcd(h & 0x3f); }
static uint8_t hour_like(uint8_t was, int h) {
	if (!(was & 0x40)) return to_bcd(h);
	return (uint8_t)(0x40 | (h >= 12 ? 0x20 : 0) | to_bcd(h % 12 ? h % 12 : 12));
}

static int alarm_is(const uint8_t * a, const uint8_t * m, int from) {
	// a: seconds, minutes, hours, day or date (the first `from` of them not there); each with its mask bit 7 set matches always
	if (from < 1 && !(a[0] & 0x80) && (a[0] & 0x7f) != (m[0] & 0x7f)) return 0;
	if (from >= 1 && (m[0] & 0x7f) != 0) return 0;
	if (!(a[1] & 0x80) && (a[1] & 0x7f) != m[1]) return 0;
	if (!(a[2] & 0x80) && hour_of(a[2] & 0x7f) != hour_of(m[2])) return 0;
	if (!(a[3] & 0x80) && ((a[3] & 0x40) ? (a[3] & 0x0f) != m[3] : (a[3] & 0x3f) != m[4])) return 0;
	return 1;
}

static void tick(chip_t * c) {
	uint8_t * m = c->mem;
	c->writes++;
	int s = bcd(m[0] & 0x7f) + 1, mi = bcd(m[1]), h = hour_of(m[2]);
	if (s > 59) { s = 0; mi++; }
	if (mi > 59) { mi = 0; h++; }
	if (h > 23) {
		static const int DAYS[12] = { 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31 };
		h = 0;
		m[3] = (uint8_t)(m[3] % 7 + 1);
		int d = bcd(m[4]) + 1, mo = bcd(m[5] & 0x1f), y = bcd(m[6]);
		int last = mo >= 1 && mo <= 12 ? DAYS[mo - 1] + (mo == 2 && y % 4 == 0) : 31;
		if (d > last) { d = 1; mo++; }
		if (mo > 12) {
			mo = 1;
			if (++y > 99) { y = 0; if (c->kind == CHIP_DS3231) m[5] ^= 0x80; }
		}
		m[4] = to_bcd(d);
		m[5] = (uint8_t)((m[5] & 0x80) | to_bcd(mo));
		m[6] = to_bcd(y);
	}
	m[0] = to_bcd(s);
	m[1] = to_bcd(mi);
	m[2] = hour_like(m[2], h);
	if (c->kind == CHIP_DS3231) {
		if (alarm_is(m + 7, m, 0)) m[15] |= 1;
		uint8_t a2[4] = { 0, m[11], m[12], m[13] };
		if (alarm_is(a2, m, 1)) m[15] |= 2;
	}
}

static void rtc_run(chips_t * b, chip_t * c) {
	if (c->kind == CHIP_DS1307 && (c->mem[0] & 0x80)) { c->t = b->avr->cycle + b->avr->frequency; return; } // halted (CH)
	while (b->avr->cycle >= c->t) {
		tick(c);
		c->t += b->avr->frequency;
	}
	if (c->kind == CHIP_DS3231) {
		// quarters of a degree, bits 7 and 6 of the low byte
		int q = (int)(c->in[0] * 4 + (c->in[0] < 0 ? -0.5 : 0.5));
		c->mem[0x11] = (uint8_t)(q >> 2);
		c->mem[0x12] = (uint8_t)((q & 3) << 6);
	}
}

static uint8_t rtc_wrap(chip_t * c, int a) { return (uint8_t)(a > (c->kind == CHIP_DS1307 ? 0x3f : 0x12) ? 0 : a); }

static void rtc_write(chips_t * b, chip_t * c, uint8_t d) {
	if (c->got == 0) { c->ptr = rtc_wrap(c, d); return; }
	int a = c->ptr;
	c->ptr = rtc_wrap(c, a + 1);
	c->writes++;
	if (a == 0) c->t = b->avr->cycle + b->avr->frequency; // the divider starts again
	if (c->kind == CHIP_DS1307) { c->mem[a] = d; return; }
	switch (a) {
	case 0x00: d &= 0x7f; break;
	case 0x0e: d &= 0xdf; break; // CONV: a conversion is over at once
	case 0x0f: d = (uint8_t)((d & 0x08) | (c->mem[0x0f] & d & 0x83)); break; // the flags can only be cleared
	case 0x11: case 0x12: return;
	}
	c->mem[a] = d;
}

static uint8_t rtc_read(chip_t * c) {
	uint8_t v = c->ptr < 7 ? c->snap[c->ptr] : c->mem[c->ptr];
	c->ptr = rtc_wrap(c, c->ptr + 1);
	return v;
}

// ---- all of them
static void run(chips_t * b, chip_t * c) {
	switch (c->kind) {
	case CHIP_MCP4725: if (c->busy && b->avr->cycle >= c->t) c->busy = 0; break;
	case CHIP_ADS1115: case CHIP_ADS1015: adc_run(b, c); break;
	case CHIP_MCP23017: case CHIP_MCP23008: port_run(c); break;
	case CHIP_DS1307: case CHIP_DS3231: rtc_run(b, c); break;
	default: sensors_run(b, c); break;
	}
}

static void power_on(chips_t * b, chip_t * c) {
	c->got = 0;
	switch (c->kind) {
	case CHIP_MCP4725: dac_reset(c); break;
	case CHIP_ADS1115: case CHIP_ADS1015:
		c->w[0] = 0; c->w[1] = 0x8583; c->w[2] = 0x8000; c->w[3] = 0x7fff;
		c->busy = c->hits = c->alert = 0;
		break;
	case CHIP_MCP23017: case CHIP_MCP23008: port_reset(c); break;
	case CHIP_DS1307: case CHIP_DS3231: c->t = b->avr->cycle + b->avr->frequency; break; // (the battery keeps the registers)
	default: sensors_reset(b, c); break;
	}
}

int chips_add(chips_t * b, int kind, uint8_t addr) {
	if (b->n >= 8) return 0;
	chip_t * c = &b->c[b->n++];
	memset(c, 0, sizeof *c);
	c->kind = kind;
	c->addr = addr;
	c->in[16] = 1;
	switch (kind) {
	case CHIP_MCP4725: c->size = 2; c->mem[0] = 0x08; break; // from the factory: the middle, powered
	case CHIP_DS1307: c->size = 64; c->mem[0] = 0x80; c->mem[3] = c->mem[4] = c->mem[5] = 1; c->mem[7] = 0x03; break; // halted until it is set
	case CHIP_DS3231: c->size = 19; c->mem[3] = c->mem[4] = c->mem[5] = 1; c->mem[0x0e] = 0x1c; c->mem[0x0f] = 0x88; c->in[0] = 25; break;
	default: break;
	}
	power_on(b, c);
	return 1;
}

chip_t * chips_at(chips_t * b, uint8_t addr) {
	for (int i = 0; i < b->n; i++)
		if (b->c[i].addr == addr) return &b->c[i];
	return NULL;
}

void chips_set(chips_t * b, chip_t * c, int powered, int present, const double * in, int n) {
	for (int i = 0; i < n && i < CHIP_IN; i++) c->in[i] = in[i];
	if (powered && !c->powered) power_on(b, c);
	c->powered = powered;
	c->present = present;
	if (powered) run(b, c);
}

void chips_out(chips_t * b, chip_t * c, double * out) {
	memset(out, 0, CHIP_OUT * sizeof *out);
	uint8_t * m = c->mem;
	switch (c->kind) {
	case CHIP_MCP4725: out[0] = c->dac / 4096.0; out[1] = c->pd; break;
	case CHIP_ADS1115: case CHIP_ADS1015: {
		int off = (c->w[1] & 3) == 3, ready = (c->w[3] & 0x8000) && !(c->w[2] & 0x8000);
		// active low (COMP_POL = 0): pulled down while asserted; active high: let go while asserted. As "ready" it is always active low
		out[0] = !off && ((c->w[1] & 8) && !ready ? !c->alert : c->alert);
		break;
	}
	case CHIP_MCP23017: case CHIP_MCP23008:
		for (int i = 0; i < (c->kind == CHIP_MCP23008 ? 8 : 16); i++) {
			int p = i >> 3, bit = 1 << (i & 7);
			out[i] = (c->reg[IODIR + p] & bit) ? ((c->reg[GPPU + p] & bit) ? 1 : 0) : ((c->reg[OLAT + p] & bit) ? 3 : 2);
		}
		for (int p = 0; p < 2; p++) {
			int on = (c->reg[IOCON] & 0x40) ? c->irq[0] || c->irq[1] : c->irq[p];
			if (c->reg[IOCON] & 4) out[16 + p] = on ? 0 : 2;                      // open drain
			else out[16 + p] = (c->reg[IOCON] & 2) ? on : !on;                    // INTPOL
		}
		break;
	case CHIP_DS1307: {
		static const double HZ[4] = { 1, 4096, 8192, 32768 };
		double hz = HZ[m[7] & 3];
		if (!(m[7] & 0x10)) out[0] = (m[7] >> 7) & 1;
		else if (m[0] & 0x80) out[0] = 1;
		// 1 Hz: falls as the registers change
		else if (hz == 1) out[0] = b->avr->cycle + b->avr->frequency / 2 >= c->t;
		else out[1] = hz;
		break;
	}
	case CHIP_DS3231: {
		static const double HZ[4] = { 1, 1024, 4096, 8192 };
		double hz = HZ[(m[0x0e] >> 3) & 3];
		if (m[0x0e] & 4) out[0] = !(m[0x0f] & m[0x0e] & 3);
		else if (hz == 1) out[0] = b->avr->cycle + b->avr->frequency / 2 >= c->t;
		else out[1] = hz;
		out[2] = (m[0x0f] >> 3) & 1;
		break;
	}
	default: sensors_out(c, out); break;
	}
}

static void reply(chips_t * b, uint8_t msg, uint8_t addr, uint8_t data) { avr_raise_irq(b->in, avr_twi_irq_msg(msg, addr, data)); }

int chips_twi(chips_t * b, avr_twi_msg_irq_t m) {
	uint8_t msg = m.u.twi.msg, addr = m.u.twi.addr;
	if (msg & TWI_COND_STOP) b->sel = -1;
	if (msg & TWI_COND_START) {
		b->sel = -1;
		for (int i = 0; i < b->n; i++) {
			chip_t * c = &b->c[i];
			if (!c->present || c->addr != (addr >> 1)) continue;
			run(b, c);
			b->sel = i;
			b->reading = addr & 1;
			c->got = 0;
			memcpy(c->snap, c->mem, sizeof c->snap);
			reply(b, TWI_COND_ACK, addr, 1);
			return 1;
		}
		return 0;
	}
	if (b->sel < 0) return 0;
	chip_t * c = &b->c[b->sel];
	if ((msg & TWI_COND_WRITE) && !b->reading) {
		uint8_t d = m.u.twi.data;
		run(b, c);
		switch (c->kind) {
		case CHIP_MCP4725: dac_write(b, c, d); break;
		case CHIP_ADS1115: case CHIP_ADS1015: adc_write(b, c, d); break;
		case CHIP_MCP23017: case CHIP_MCP23008: port_write(c, d); break;
		case CHIP_DS1307: case CHIP_DS3231: rtc_write(b, c, d); break;
		default: sensors_write(b, c, d); break;
		}
		c->got++;
		reply(b, TWI_COND_ACK, addr, 1);
	} else if ((msg & TWI_COND_READ) && b->reading) {
		uint8_t v;
		switch (c->kind) {
		case CHIP_MCP4725: v = dac_read(c, c->got); break;
		case CHIP_ADS1115: case CHIP_ADS1015: v = adc_read(c, c->got); break;
		case CHIP_MCP23017: case CHIP_MCP23008: v = port_reads(c); break;
		case CHIP_DS1307: case CHIP_DS3231: v = rtc_read(c); break;
		default: v = sensors_read(c); break;
		}
		c->got++;
		reply(b, TWI_COND_READ, addr, v);
	}
	return 1;
}
