// The parts on the chip's pins: see pin_parts.h. From the data sheets: Microchip MCP3004/3008 (DS21295D, section 5), MCP3204/3208 (DS21298E,
// sections 5 and 6), MCP4921/4922 (DS21897B, sections 4 and 5), MCP3202 (DS21034F, section 5), MCP4131 (DS22060B, sections 4, 6 and 7), 25AA256/25LC256 (DS20001822H,
// section 2) and 23A1024/23LC1024 (DS20005142, section 2), Maxim MAX7219 (19-4452) and DS18B20, Aosong AM2303, Worldsemi WS2812B, ElecFreaks
// HC-SR04, Avia HX711.
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include "pin_parts.h"
#include "avr_ioport.h"
#include "sim_cycle_timers.h"

#define MAX_LINES 32
#define MAX_PIN_PARTS 16

// a pin of the chip with parts' wires on it
typedef struct {
	pinparts_t * b;
	uint8_t port, bit;
	avr_irq_t * irq;
	int ddr, out;      // what the chip does: an output, and the level it gives (as an input: its pull-up)
	int held;          // it holds the wire low
	int idle;          // the circuit's level while nobody drives
	int level;
	int drivable;      // a part can drive it
} line_t;

typedef struct {
	int kind;
	line_t * w[PART_WIRES];
	int pull[PART_WIRES];   // what the part does to its wires: -1 nothing, 0 low, 1 high
	int powered;
	double in[PART_IN];
	uint32_t num;
	uint8_t * mem;
	uint32_t size, writes;
	// what goes on: a state, a count, a shift register, times
	int st, n, cmd, bit_out, sel;
	uint32_t sr, addr;
	uint64_t t0, t1, on_since;
	uint8_t reg[16], buf[64], given[64];
	int64_t code;
} part_t;

struct pinparts_t {
	avr_t * avr;
	int * driving;
	line_t line[MAX_LINES];
	int nlines;
	part_t part[MAX_PIN_PARTS];
	int n;
};

static uint64_t us(pinparts_t * b, double t) { return (uint64_t)(t * 1e-6 * b->avr->frequency + 0.5); }

static void edge(pinparts_t * b, part_t * p, int wire, int level);
static avr_cycle_count_t on_time(avr_t * avr, avr_cycle_count_t when, void * param);

// ---- the lines
static int level_of(line_t * l) {
	pinparts_t * b = l->b;
	if (l->ddr) return l->out;
	int v = -1;
	for (int i = 0; i < b->n; i++)
		for (int k = 0; k < PART_WIRES; k++)
			if (b->part[i].w[k] == l && b->part[i].pull[k] >= 0) {
				if (b->part[i].pull[k] == 0) return 0;
				v = 1;
			}
	if (v >= 0) return v;
	return l->idle || l->out;
}

// the chip's input bit follows the line. A cycle later: simavr itself writes the bit after telling of a change of the port's registers
static avr_cycle_count_t settle(avr_t * avr, avr_cycle_count_t when, void * param) {
	line_t * l = param; (void)avr; (void)when;
	if (l->ddr) return 0;
	int was = *l->b->driving;
	*l->b->driving = 1;
	avr_raise_irq(l->irq, l->level);
	*l->b->driving = was;
	return 0;
}

static void update(line_t * l) {
	pinparts_t * b = l->b;
	int v = level_of(l), was = l->level;
	l->level = v;
	if (l->drivable) avr_cycle_timer_register(b->avr, 1, settle, l);
	if (v == was) return;
	for (int i = 0; i < b->n; i++)
		for (int k = 0; k < PART_WIRES; k++)
			if (b->part[i].w[k] == l && b->part[i].powered) edge(b, &b->part[i], k, v);
}

static void pull(part_t * p, int wire, int v) {
	if (p->pull[wire] == v) return;
	p->pull[wire] = v;
	if (p->w[wire]) update(p->w[wire]);
}

static void ow_edge(pinparts_t * b, part_t * p, int level);
static void dht_edge(pinparts_t * b, part_t * p, int level);

static void on_port(struct avr_irq_t * irq, uint32_t value, void * param) {
	line_t * l = param;
	if (irq->irq == IOPORT_IRQ_DIRECTION_ALL) l->ddr = (value >> l->bit) & 1;
	else l->out = (value >> l->bit) & 1;
	update(l);
	// the parts on one wire hear the chip pull it low and let it go, not one another
	int held = l->ddr && !l->out;
	if (held == l->held) return;
	l->held = held;
	for (int i = 0; i < l->b->n; i++) {
		part_t * p = &l->b->part[i];
		if (p->w[0] != l || !p->powered) continue;
		if (p->kind == PART_DS18B20) ow_edge(l->b, p, !held);
		if (p->kind == PART_DHT22) dht_edge(l->b, p, !held);
	}
}

static line_t * line_at(pinparts_t * b, uint8_t port, uint8_t bit, int make) {
	for (int i = 0; i < b->nlines; i++)
		if (b->line[i].port == port && b->line[i].bit == bit) return &b->line[i];
	if (!make || b->nlines >= MAX_LINES) return NULL;
	avr_irq_t * irq = avr_io_getirq(b->avr, AVR_IOCTL_IOPORT_GETIRQ(port), bit);
	if (!irq) return NULL;
	line_t * l = &b->line[b->nlines++];
	avr_ioport_state_t s;
	memset(l, 0, sizeof *l);
	memset(&s, 0, sizeof s);
	avr_ioctl(b->avr, AVR_IOCTL_IOPORT_GETSTATE(port), &s);
	l->b = b; l->port = port; l->bit = bit; l->irq = irq;
	l->ddr = (s.ddr >> bit) & 1;
	l->out = (s.port >> bit) & 1;
	avr_irq_register_notify(avr_io_getirq(b->avr, AVR_IOCTL_IOPORT_GETIRQ(port), IOPORT_IRQ_DIRECTION_ALL), on_port, l);
	avr_irq_register_notify(avr_io_getirq(b->avr, AVR_IOCTL_IOPORT_GETIRQ(port), IOPORT_IRQ_REG_PORT), on_port, l);
	return l;
}

// the part is woken at a time of its own (one at a time: a new one takes the place of the old)
static void wake(pinparts_t * b, part_t * p, uint64_t cycles) { avr_cycle_timer_register(b->avr, cycles ? cycles : 1, on_time, p); }
static void no_wake(pinparts_t * b, part_t * p) { avr_cycle_timer_cancel(b->avr, on_time, p); }

static pinparts_t * owner(part_t * p) {
	for (int k = 0; k < PART_WIRES; k++)
		if (p->w[k]) return p->w[k]->b;
	return NULL;
}

// ---- SPI: 0 the select, 1 the clock, 2 data in, 3 data out. A part takes DIN as the clock rises and gives DOUT as it falls, so that modes 0
// and 3 both do
static int ldac_low(part_t * p) { return p->w[3] ? !p->w[3]->level : p->in[2] < 0.5; }

// a MCP4922's input registers (reg 0..3) go to its outputs (reg 4..7) while LDAC is low
static void dac_load(part_t * p) {
	if (ldac_low(p)) memcpy(p->reg + 4, p->reg, 4);
}

static void spi_select(pinparts_t * b, part_t * p, int level) {
	switch (p->kind) {
	case PART_MAX7219:
		// LOAD rises: the last sixteen bits go into their register
		if (level && ((p->sr >> 8) & 15) != 0) p->reg[(p->sr >> 8) & 15] = (uint8_t)p->sr;
		return;
	case PART_MCP4922:
		// the select rises: the word goes into its DAC's input register, if all sixteen bits have come (those after them were not heard); the
		// outputs take it over while LDAC is low
		if (level && p->n >= 16) {
			int ch = (p->sr >> 15) & 1;
			p->reg[2 * ch] = (uint8_t)(p->sr >> 8);
			p->reg[2 * ch + 1] = (uint8_t)p->sr;
			dac_load(p);
		}
		p->n = 0; p->sr = 0;
		return;
	case PART_25LC256:
		if (!level) break;
		// the write starts as the select rises, after whole bytes
		if (p->n % 8 == 0 && p->n >= 8) {
			if (p->cmd == 0x06) p->reg[0] |= 2;
			if (p->cmd == 0x04) p->reg[0] &= (uint8_t)~2;
			if (p->cmd == 0x01 && p->n >= 16 && (p->reg[0] & 2)) {
				p->reg[0] = (uint8_t)((p->reg[0] & 0x70) | (p->sr & 0x8c));
				p->t1 = b->avr->cycle + us(b, 5000);
				p->reg[0] &= (uint8_t)~2;
			}
			if (p->cmd == 0x02 && p->n >= 32 && (p->reg[0] & 2)) {
				uint32_t page = p->addr & ~63u, prot = (p->reg[0] >> 2) & 3;
				// the upper quarter, half or all may be protected
				uint32_t from = prot == 0 ? 0x8000 : prot == 1 ? 0x6000 : prot == 2 ? 0x4000 : 0;
				if (page < from) {
					for (int i = 0; i < 64; i++)
						if (p->given[i]) p->mem[page + i] = p->buf[i];
					p->writes++;
				}
				p->t1 = b->avr->cycle + us(b, 5000);
				p->reg[0] &= (uint8_t)~2;
			}
		}
		break;
	}
	if (p->kind == PART_23LC1024 && level && p->cmd == 0x01 && p->n >= 16) p->reg[0] = (uint8_t)p->sr;
	// a new transfer, or the end of one
	p->st = 0; p->n = 0; p->cmd = -1; p->sr = 0; p->bit_out = -1;
	memset(p->given, 0, sizeof p->given);
	pull(p, 3, -1);
}

// the memory's byte to send next, and its address moved on
static uint8_t mem_read(part_t * p) {
	uint8_t v = p->mem[p->addr];
	if (p->kind == PART_23LC1024 && (p->reg[0] >> 6) == 0) return v;                                  // byte mode
	if (p->kind == PART_23LC1024 && (p->reg[0] >> 6) == 2) p->addr = (p->addr & ~31u) | ((p->addr + 1) & 31); // page mode
	else p->addr = (p->addr + 1) % p->size;
	return v;
}

static void mem_rise(pinparts_t * b, part_t * p, int din) {
	int ram = p->kind == PART_23LC1024, abits = ram ? 24 : 16, busy = b->avr->cycle < p->t1;
	p->sr = p->sr << 1 | (uint32_t)din;
	p->n++;
	if (p->n == 8) {
		p->cmd = (int)(p->sr & 0xff);
		// while it writes, the EEPROM only tells its status
		if (busy && p->cmd != 0x05) p->cmd = -2;
	}
	if ((p->cmd == 0x02 || p->cmd == 0x03) && p->n == 8 + abits) p->addr = p->sr % p->size;
	if (p->cmd == 0x02 && p->n > 8 + abits && p->n % 8 == 0) {
		if (ram) {
			uint32_t at = p->addr;
			mem_read(p);
			p->mem[at] = (uint8_t)p->sr;
		} else {
			// the page's buffer; the address goes round inside the page
			p->buf[p->addr & 63] = (uint8_t)p->sr;
			p->given[p->addr & 63] = 1;
			p->addr = (p->addr & ~63u) | ((p->addr + 1) & 63);
		}
	}
}

static void mem_fall(pinparts_t * b, part_t * p) {
	int abits = p->kind == PART_23LC1024 ? 24 : 16, from = p->cmd == 0x03 ? 8 + abits : p->cmd == 0x05 ? 8 : -1;
	if (from < 0 || p->n < from) return;
	int k = (p->n - from) % 8;
	// a byte begins: once (a clock that falls again without a rise gives the same bit)
	if (k == 0 && p->st != p->n) {
		p->st = p->n;
		p->reg[8] = p->cmd == 0x03 ? mem_read(p) : (uint8_t)(p->reg[0] | (p->kind == PART_25LC256 && b->avr->cycle < p->t1));
	}
	pull(p, 3, (p->reg[8] >> (7 - k)) & 1);
}

static void spi_clock(pinparts_t * b, part_t * p, int level, int din) {
	switch (p->kind) {
	case PART_MAX7219:
		if (level) p->sr = (p->sr << 1 | (uint32_t)din) & 0x1ffff;
		else p->bit_out = (p->sr >> 15) & 1;
		return;
	case PART_MCP4922:
		if (level && p->n < 16) { p->sr = p->sr << 1 | (uint32_t)din; p->n++; }
		return;
	case PART_MCP3008: case PART_MCP3208: case PART_MCP3204:
		if (level) {
			if (!p->st) { p->st = din; p->n = 0; p->sr = 0; return; }
			if (++p->n <= 4) p->sr = p->sr << 1 | (uint32_t)din;
		} else if (p->st) {
			if (p->n == 5) {
				// the sample is taken: one channel, or a pair of them
				int ch = (int)(p->sr & (p->kind == PART_MCP3204 ? 3 : 7)), top = p->kind == PART_MCP3008 ? 1024 : 4096;
				double v = p->in[ch] - ((p->sr & 8) ? 0 : p->in[ch ^ 1]), full = p->in[8] > 0.01 ? p->in[8] : 0.01;
				double c = floor(v / full * top);
				p->code = c < 0 ? 0 : c > top - 1 ? top - 1 : (int64_t)c;
				pull(p, 3, 0);
			} else if (p->n > 5) {
				// ten bits (or twelve), then the same from the last one on
				int k = p->n - 6, last = p->kind == PART_MCP3008 ? 9 : 11;
				pull(p, 3, k <= last ? (int)(p->code >> (last - k)) & 1 : k <= 2 * last ? (int)(p->code >> (k - last)) & 1 : 0);
			}
		}
		return;
	case PART_MCP3202:
		if (level) {
			if (!p->st) { p->st = din; p->n = 0; p->sr = 0; return; }
			if (++p->n <= 3) p->sr = p->sr << 1 | (uint32_t)din; // one channel or both, which, the highest bit first
		} else if (p->st) {
			if (p->n == 3) {
				int ch = (p->sr >> 1) & 1;
				double v = p->in[ch] - ((p->sr & 4) ? 0 : p->in[ch ^ 1]), full = p->in[2] > 0.01 ? p->in[2] : 0.01;
				double c = floor(v / full * 4096);
				p->code = c < 0 ? 0 : c > 4095 ? 4095 : (int64_t)c;
				pull(p, 3, 0);
			} else if (p->n > 3) {
				// twelve bits; then zeros, or the same from the last one on
				int k = p->n - 4;
				pull(p, 3, k <= 11 ? (int)(p->code >> (11 - k)) & 1 : k <= 22 && !(p->sr & 1) ? (int)(p->code >> (k - 11)) & 1 : 0);
			}
		}
		return;
	case PART_MCP4131: {
		// commands one after the other while it is selected: eight bits to step, sixteen to write; a wrong one, and it waits for the select
		if (!level || p->st) return;
		p->sr = p->sr << 1 | (uint32_t)din;
		p->n++;
		uint32_t c = p->n == 16 ? p->sr >> 8 : p->sr;
		int at = (c >> 4) & 15, what = (c >> 2) & 3;
		if (p->n == 8) {
			if (what == 1 && at == 0) { if (p->reg[0] < 128) p->reg[0]++; }
			else if (what == 2 && at == 0) { if (p->reg[0] > 0) p->reg[0]--; }
			else if (what == 0 && (at == 0 || at == 4)) return; // its second byte is to come
			else if (what == 3) return;
			else p->st = 1;
			p->n = 0; p->sr = 0;
		} else if (p->n == 16) {
			uint32_t v = p->sr & 0x1ff;
			if (what == 0 && at == 0) p->reg[0] = (uint8_t)(v > 128 ? 128 : v);
			else if (what == 0) p->reg[1] = (uint8_t)v;
			p->n = 0; p->sr = 0;
		}
		return;
	}
	default:
		if (level) mem_rise(b, p, din);
		else mem_fall(b, p);
	}
}

// what a MAX7219 hears on DIN: the pin, or DOUT of the one before it
static int spi_din(pinparts_t * b, part_t * p, int pin) {
	if (p->kind == PART_MAX7219 && p->num) return b->part[p->num - 1].bit_out == 1;
	return pin;
}

static int spi_kind(int kind) { return kind <= PART_23LC1024 || kind >= PART_MCP3208; }
static int spi_listens(part_t * p) { return p->kind == PART_MAX7219 || (p->w[0] && !p->w[0]->level); }

int pinparts_spi(pinparts_t * b, uint8_t byte, int lsb_first, uint8_t sck, uint8_t mosi, uint8_t miso) {
	int reply = 0;
	line_t * back = line_at(b, 'B', miso, 0);
	for (int i = 0; i < 8; i++) {
		int at = lsb_first ? i : 7 - i, bit = (byte >> at) & 1;
		if (back) reply |= back->level << at;
		for (int level = 1; level >= 0; level--)
			for (int k = 0; k < b->n; k++) {
				part_t * p = &b->part[k];
				if (!spi_kind(p->kind) || !p->powered || !p->w[1] || p->w[1]->port != 'B' || p->w[1]->bit != sck || !spi_listens(p)) continue;
				int mine = p->w[2] && p->w[2]->port == 'B' && p->w[2]->bit == mosi;
				spi_clock(b, p, level, spi_din(b, p, mine ? bit : p->w[2] ? p->w[2]->level : 0));
			}
	}
	return back ? reply : -1;
}

// ---- DS18B20: wire 0. reg 0..8 the scratchpad, 9..12 the bits of the ROM being heard or sent; mem TH, TL and the configuration
enum { OW_IDLE, OW_ROM, OW_MATCH, OW_SEARCH, OW_FUNC, OW_WRITE, OW_READ, OW_BUSY };

static uint8_t ow_crc(const uint8_t * d, int n) {
	uint8_t c = 0;
	for (int i = 0; i < n; i++)
		for (int k = 0, v = d[i]; k < 8; k++, v >>= 1) c = (uint8_t)(((c ^ v) & 1) ? (c >> 1) ^ 0x8c : c >> 1);
	return c;
}

static void ow_rom(part_t * p, uint8_t * r) {
	r[0] = 0x28;
	for (int i = 0; i < 4; i++) r[1 + i] = (uint8_t)(p->num >> (8 * i));
	r[5] = r[6] = 0;
	r[7] = ow_crc(r, 7);
}

static int ow_bits(part_t * p) { return 9 + ((p->reg[4] >> 5) & 3); }

static void ow_convert(part_t * p) {
	double t = p->in[0] < -55 ? -55 : p->in[0] > 125 ? 125 : p->in[0];
	int raw = (int)floor(t * 16 + 0.5) & ~((1 << (12 - ow_bits(p))) - 1);
	p->reg[0] = (uint8_t)raw;
	p->reg[1] = (uint8_t)(raw >> 8);
	p->code = raw;
}

// a conversion that is over leaves its result
static void ow_run(pinparts_t * b, part_t * p) {
	if (p->t1 && b->avr->cycle >= p->t1) { p->t1 = 0; ow_convert(p); }
}

static void ow_send(part_t * p, const uint8_t * d, int n) { memcpy(p->buf, d, (size_t)n); p->sel = n * 8; p->n = 0; }

static void ow_byte(pinparts_t * b, part_t * p, uint8_t c) {
	uint8_t r[9];
	if (p->st == OW_ROM) {
		p->n = 0; p->sr = 0;
		ow_rom(p, r);
		switch (c) {
		case 0x33: ow_send(p, r, 8); p->st = OW_READ; p->cmd = 1; return;
		case 0x55: memcpy(p->buf, r, 8); p->st = OW_MATCH; return;
		case 0xcc: p->st = OW_FUNC; return;
		case 0xec: {
			// only those whose last measurement is past their limits
			int t = (int)p->code >> 4;
			if (t < (int8_t)p->reg[2] && t > (int8_t)p->reg[3]) { p->st = OW_IDLE; return; }
		} // fall through
		case 0xf0: memcpy(p->buf, r, 8); p->st = OW_SEARCH; p->cmd = 0; return;
		default: p->st = OW_IDLE; return;
		}
	}
	if (p->st == OW_WRITE) {
		p->reg[2 + p->sel] = p->sel == 2 ? (uint8_t)((c & 0x60) | 0x1f) : c;
		p->sel++;
		p->n = 0;
		if (p->sel == 3) p->st = OW_IDLE;
		return;
	}
	p->n = 0; p->sr = 0;
	switch (c) {
	case 0x44:
		p->t1 = b->avr->cycle + us(b, 93750.0 * (1 << (ow_bits(p) - 9)));
		p->st = OW_BUSY;
		return;
	case 0x4e: p->st = OW_WRITE; p->sel = 0; return;
	case 0xbe:
		memcpy(r, p->reg, 8);
		r[8] = ow_crc(r, 8);
		ow_send(p, r, 9);
		p->st = OW_READ; p->cmd = 0;
		return;
	case 0x48: memcpy(p->mem, p->reg + 2, 3); p->writes++; p->st = OW_BUSY; return;
	case 0xb8: memcpy(p->reg + 2, p->mem, 3); p->st = OW_BUSY; return;
	case 0xb4: p->buf[0] = p->in[1] > 0.5 ? 0xff : 0; p->sel = 8; p->st = OW_READ; p->cmd = 0; return;
	default: p->st = OW_IDLE;
	}
}

// the master pulls the line down (level 0) or lets it go; what the part itself does to it is not heard here
static void ow_edge(pinparts_t * b, part_t * p, int level) {
	ow_run(b, p);
	if (!level) {
		p->t0 = b->avr->cycle;
		int bit = 1;
		if (p->st == OW_READ) {
			bit = p->n < p->sel ? (p->buf[p->n >> 3] >> (p->n & 7)) & 1 : 1;
			if (++p->n >= p->sel && p->cmd == 1) { p->st = OW_FUNC; p->n = 0; p->sr = 0; p->cmd = 0; }
			p->bit_out = 1;
		} else if (p->st == OW_BUSY) bit = p->t1 == 0;
		else if (p->st == OW_SEARCH && p->cmd < 2) {
			// the bit, then its complement; the third slot is the master's choice
			bit = ((p->buf[p->n >> 3] >> (p->n & 7)) & 1) ^ p->cmd;
			p->cmd++;
			p->bit_out = 1;
		} else p->bit_out = 0;
		if (!bit) { pull(p, 0, 0); wake(b, p, us(b, 30)); }
		return;
	}
	uint64_t low = b->avr->cycle - p->t0;
	if (low >= us(b, 470)) {
		// a reset: the presence pulse 30 us later
		p->st = OW_ROM; p->n = 0; p->sr = 0; p->bit_out = 2;
		wake(b, p, us(b, 30));
		return;
	}
	if (p->bit_out == 1) return; // the part's own slot
	int bit = low < us(b, 15);
	switch (p->st) {
	case OW_ROM: case OW_FUNC: case OW_WRITE:
		p->sr = p->sr >> 1 | (uint32_t)bit << 7;
		if (++p->n == 8) ow_byte(b, p, (uint8_t)p->sr);
		break;
	case OW_MATCH: case OW_SEARCH:
		if (((p->buf[p->n >> 3] >> (p->n & 7)) & 1) != bit) { p->st = OW_IDLE; break; }
		p->cmd = 0;
		if (++p->n == 64) { p->st = OW_FUNC; p->n = 0; p->sr = 0; }
		break;
	}
}

// ---- DHT22: wire 0. st: 0 waiting, 1.. the steps of the answer
static void dht_step(pinparts_t * b, part_t * p) {
	// 80 us low, 80 us high, forty bits of 50 us low and 27 or 70 us high, 50 us low
	int k = p->st++;
	if (k == 1) { pull(p, 0, 0); wake(b, p, us(b, 80)); }
	else if (k == 2) { pull(p, 0, -1); wake(b, p, us(b, 80)); }
	else if (k < 83) {
		int i = (k - 3) / 2;
		if ((k - 3) % 2 == 0) { pull(p, 0, 0); wake(b, p, us(b, 50)); }
		else { pull(p, 0, -1); wake(b, p, us(b, ((p->buf[i >> 3] >> (7 - (i & 7))) & 1) ? 70 : 27)); }
	} else if (k == 83) { pull(p, 0, 0); wake(b, p, us(b, 50)); }
	else { pull(p, 0, -1); p->st = 0; }
}

static void dht_edge(pinparts_t * b, part_t * p, int level) {
	if (p->st) return;
	if (!level) { p->t0 = b->avr->cycle; p->n = 1; return; }
	// asked by a low of a millisecond (800 us does), answered from a second after the supply came
	if (!p->n || b->avr->cycle - p->t0 < us(b, 800) || b->avr->cycle - p->on_since < us(b, 1e6)) return;
	p->n = 0;
	// a new measurement at most every two seconds: sooner, the last one again
	if (!p->t1 || b->avr->cycle - p->t1 >= us(b, 1.7e6)) {
		int rh = (int)floor(p->in[1] * 10 + 0.5), t = (int)floor(fabs(p->in[0]) * 10 + 0.5);
		p->buf[0] = (uint8_t)(rh >> 8); p->buf[1] = (uint8_t)rh;
		p->buf[2] = (uint8_t)((t >> 8) | (p->in[0] < 0 ? 0x80 : 0)); p->buf[3] = (uint8_t)t;
		p->buf[4] = (uint8_t)(p->buf[0] + p->buf[1] + p->buf[2] + p->buf[3]);
		p->t1 = b->avr->cycle;
	}
	p->st = 1;
	wake(b, p, us(b, 30));
}

// ---- WS2812B: wire 0; mem the colours shown (green, red, blue of each), `rx` behind them the ones coming in
static void led_latch(pinparts_t * b, part_t * p) {
	if (!p->n || p->w[0]->level || b->avr->cycle - p->t1 < us(b, 50)) return;
	memcpy(p->mem, p->mem + p->size, (size_t)(p->n / 24) * 3 < p->size ? (size_t)(p->n / 24) * 3 : p->size);
	p->n = 0;
	p->writes++;
}

static void led_edge(pinparts_t * b, part_t * p, int level) {
	uint64_t now = b->avr->cycle;
	if (level) {
		if (p->n && now - p->t1 >= us(b, 50)) { p->w[0]->level = 0; led_latch(b, p); p->w[0]->level = 1; }
		p->t0 = now;
		return;
	}
	p->t1 = now;
	// 0.4 us is a 0, 0.85 us a 1
	int bit = now - p->t0 >= us(b, 0.6);
	uint32_t at = (uint32_t)p->n >> 3;
	if (at < p->size) {
		uint8_t * m = p->mem + p->size + at;
		*m = (uint8_t)(*m << 1 | bit);
	}
	p->n++;
}

// ---- HC-SR04: 0 TRIG, 1 ECHO
static void sonar_edge(pinparts_t * b, part_t * p, int level) {
	if (level) { p->t0 = b->avr->cycle; return; }
	if (p->st || b->avr->cycle - p->t0 < us(b, 10)) return;
	// eight cycles of 40 kHz go out before ECHO rises
	p->st = 1;
	wake(b, p, us(b, 200));
}

static void sonar_step(pinparts_t * b, part_t * p) {
	if (p->st == 1) {
		double cm = p->in[0] * 100;
		pull(p, 1, 1);
		p->st = 2;
		// 58 us a centimetre; nothing heard within its range: it gives up
		wake(b, p, us(b, cm < 2 ? 116 : cm > 400 ? 38000 : cm * 58));
	} else {
		pull(p, 1, 0);
		p->st = 0;
	}
}

// ---- HX711: 0 PD_SCK, 1 DOUT. n: the clocks of this reading, sel: the channel and gain (25..27 clocks)
static void scale_wait(pinparts_t * b, part_t * p, int conversions) {
	p->t1 = b->avr->cycle + us(b, (p->in[5] > 0.5 ? 12500.0 : 100000.0) * conversions);
	p->st = 1;
	pull(p, 1, 1);
	wake(b, p, p->t1 - b->avr->cycle);
}

static void scale_measure(pinparts_t * b, part_t * p) {
	double gain = p->sel == 26 ? 32 : p->sel == 27 ? 64 : 128, v = p->sel == 26 ? p->in[2] - p->in[3] : p->in[0] - p->in[1];
	double c = floor(v * gain / (p->in[4] > 0.1 ? p->in[4] : 0.1) * 16777216.0 + 0.5);
	p->code = (int64_t)(c > 8388607 ? 8388607 : c < -8388608 ? -8388608 : c);
	p->st = 2;
	pull(p, 1, 0);
	wake(b, p, us(b, p->in[5] > 0.5 ? 12500 : 100000));
}

static void scale_edge(pinparts_t * b, part_t * p, int level) {
	if (!level) {
		if (p->st == 3) scale_wait(b, p, 4); // up again: four conversions to settle
		return;
	}
	p->t0 = b->avr->cycle;
	if (p->st == 2) {
		p->n++;
		pull(p, 1, p->n <= 24 ? (int)((p->code & 0xffffff) >> (24 - p->n)) & 1 : 1);
	}
	wake(b, p, us(b, 60));
}

static void scale_time(pinparts_t * b, part_t * p) {
	uint64_t now = b->avr->cycle;
	if (p->w[0]->level) {
		// PD_SCK held high: powered down
		if (now - p->t0 < us(b, 60)) { wake(b, p, p->t0 + us(b, 60) - now); return; }
		p->st = 3; p->n = 0; p->sel = 25;
		pull(p, 1, 1);
	} else if (p->st == 1) {
		if (now < p->t1) wake(b, p, p->t1 - now);
		else scale_measure(b, p);
	} else if (p->st == 2) {
		if (p->n == 0) scale_measure(b, p);
		else if (p->n < 25) wake(b, p, us(b, 1000));
		else {
			// the reading is over; another channel or gain takes four conversions to settle
			int sel = p->n > 27 ? 27 : p->n, other = sel != p->sel;
			p->sel = sel;
			p->n = 0;
			scale_wait(b, p, other ? 4 : 1);
		}
	}
}

// ---- all of them
static void edge(pinparts_t * b, part_t * p, int wire, int level) {
	switch (p->kind) {
	case PART_MCP3008: case PART_MAX7219: case PART_25LC256: case PART_23LC1024: case PART_MCP3208: case PART_MCP3204: case PART_MCP4922:
	case PART_MCP3202: case PART_MCP4131:
		if (wire == 0) spi_select(b, p, level);
		else if (wire == 3 && p->kind == PART_MCP4922) dac_load(p);
		else if (wire == 1 && spi_listens(p)) spi_clock(b, p, level, spi_din(b, p, p->w[2] ? p->w[2]->level : 0));
		break;
	case PART_WS2812B: led_edge(b, p, level); break;
	case PART_HCSR04: if (wire == 0) sonar_edge(b, p, level); break;
	case PART_HX711: if (wire == 0) scale_edge(b, p, level); break;
	}
}

static avr_cycle_count_t on_time(avr_t * avr, avr_cycle_count_t when, void * param) {
	part_t * p = param; (void)avr; (void)when;
	pinparts_t * b = owner(p);
	if (!b || !p->powered) return 0;
	switch (p->kind) {
	case PART_DS18B20:
		if (p->bit_out == 2 && p->pull[0] != 0) { p->bit_out = 3; pull(p, 0, 0); wake(b, p, us(b, 120)); }
		else { if (p->bit_out == 3) p->bit_out = 0; pull(p, 0, -1); }
		break;
	case PART_DHT22: dht_step(b, p); break;
	case PART_HCSR04: sonar_step(b, p); break;
	case PART_HX711: scale_time(b, p); break;
	}
	return 0;
}

static void power(pinparts_t * b, part_t * p, int on) {
	no_wake(b, p);
	p->powered = on;
	p->st = p->n = p->sel = 0;
	p->sr = 0; p->t0 = p->t1 = 0; p->code = 0; p->cmd = -1; p->bit_out = 0;
	p->on_since = b->avr->cycle;
	memset(p->reg, 0, sizeof p->reg);
	memset(p->given, 0, sizeof p->given);
	for (int k = 0; k < PART_WIRES; k++) pull(p, k, -1);
	if (p->kind == PART_WS2812B) memset(p->mem, 0, p->size * 2);
	if (p->kind == PART_23LC1024) memset(p->mem, 0, p->size);
	if (!on) return;
	switch (p->kind) {
	case PART_23LC1024: p->reg[0] = 0x40; break;
	case PART_MCP4131: p->reg[0] = 64; p->reg[1] = 0xff; break;
	case PART_DS18B20: {
		// 85 degrees until the first conversion
		static const uint8_t S[8] = { 0x50, 0x05, 0, 0, 0, 0xff, 0x0c, 0x10 };
		memcpy(p->reg, S, 8);
		memcpy(p->reg + 2, p->mem, 3);
		p->code = 0x550;
		break;
	}
	case PART_HCSR04: pull(p, 1, 0); break;
	case PART_HX711: p->sel = 25; scale_wait(b, p, 4); break;
	}
}

pinparts_t * pinparts_new(avr_t * avr, int * driving) {
	pinparts_t * b = calloc(1, sizeof *b);
	b->avr = avr;
	b->driving = driving;
	return b;
}

void pinparts_free(pinparts_t * b) {
	if (!b) return;
	for (int i = 0; i < b->n; i++) free(b->part[i].mem);
	free(b);
}

int pinparts_add(pinparts_t * b, int kind, const uint8_t * ports, const uint8_t * bits, uint32_t num) {
	if (b->n >= MAX_PIN_PARTS) return -1;
	part_t * p = &b->part[b->n];
	memset(p, 0, sizeof *p);
	p->kind = kind;
	p->num = num;
	for (int k = 0; k < PART_WIRES; k++) {
		p->pull[k] = -1;
		if (ports[k]) p->w[k] = line_at(b, ports[k], bits[k], 1);
	}
	// without these wires it hears nothing
	int need = spi_kind(kind) ? 2 : kind >= PART_HCSR04 ? 2 : 1;
	for (int k = 0; k < need; k++)
		if (!p->w[k]) return -1;
	int out = spi_kind(kind) ? 3 : kind >= PART_HCSR04 ? 1 : kind == PART_WS2812B ? -1 : 0;
	if (kind == PART_MAX7219 || kind == PART_MCP4922 || kind == PART_MCP4131) out = -1;
	if (out >= 0 && p->w[out]) p->w[out]->drivable = 1;
	uint32_t room = 0;
	switch (kind) {
	case PART_25LC256: p->size = room = 32768; break;
	case PART_23LC1024: p->size = room = 131072; break;
	case PART_DS18B20: p->size = room = 3; break;
	case PART_WS2812B: p->size = num * 3; room = num * 6; break;
	}
	if (room) {
		p->mem = malloc(room);
		if (!p->mem) return -1;
		memset(p->mem, kind == PART_25LC256 ? 0xff : 0, room);
	}
	// from the factory: 75 and 70 degrees, twelve bits
	if (kind == PART_DS18B20) { p->mem[0] = 75; p->mem[1] = 70; p->mem[2] = 0x7f; }
	return b->n++;
}

void pinparts_set(pinparts_t * b, int id, int powered, const double * in, int n) {
	if (id < 0 || id >= b->n) return;
	part_t * p = &b->part[id];
	for (int i = 0; i < n && i < PART_IN; i++) p->in[i] = in[i];
	if (!!powered != p->powered) power(b, p, !!powered);
	if (p->powered && p->kind == PART_MCP4922) {
		dac_load(p);
		// SHDN held low takes the "on" bits away, until the next word
		if (p->in[3] < 0.5) for (int k = 0; k < 8; k += 2) p->reg[k] &= (uint8_t)~0x10;
	}
	if (p->powered && p->kind == PART_WS2812B) led_latch(b, p);
	if (p->powered && p->kind == PART_DS18B20) ow_run(b, p);
}

// what a digit's register shows in its segments (bit 6 the segment a … bit 0 g, bit 7 the point)
static uint8_t max_segments(part_t * p, int digit) {
	static const uint8_t FONT[16] = { 0x7e, 0x30, 0x6d, 0x79, 0x33, 0x5b, 0x5f, 0x70, 0x7f, 0x7b, 0x01, 0x4f, 0x37, 0x0e, 0x67, 0x00 };
	uint8_t v = p->reg[1 + digit];
	return ((p->reg[9] >> digit) & 1) ? (uint8_t)(FONT[v & 15] | (v & 0x80)) : v;
}

void pinparts_out(pinparts_t * b, int id, double * out) {
	memset(out, 0, PART_OUT * sizeof *out);
	if (id < 0 || id >= b->n) return;
	part_t * p = &b->part[id];
	if (p->kind == PART_HCSR04) out[0] = p->pull[1] == 1;
	if (p->kind == PART_MCP4131 && p->powered) { out[0] = p->reg[0]; out[1] = p->reg[1] & 15; }
	if (p->kind == PART_MCP4922 && p->powered)
		for (int k = 0; k < 2; k++) {
			int hi = p->reg[4 + 2 * k];
			out[2 * k] = ((hi & 15) << 8 | p->reg[5 + 2 * k]) / 4096.0 * ((hi & 0x20) ? 1 : 2);
			out[2 * k + 1] = (hi >> 4) & 1;
		}
	if (p->kind != PART_MAX7219 || !p->powered) return;
	int test = p->reg[15] & 1, digits = test ? 8 : (p->reg[11] & 7) + 1;
	if (!test && !(p->reg[12] & 1)) return; // shut down
	out[8] = digits;
	out[9] = test ? 31.0 / 32 : (2 * (p->reg[10] & 15) + 1) / 32.0;
	for (int k = 0; k < digits; k++) out[k] = test ? 0xff : max_segments(p, k);
}

uint8_t * pinparts_mem(pinparts_t * b, int id, uint32_t * size, uint32_t * writes) {
	if (id < 0 || id >= b->n) return NULL;
	*size = b->part[id].size;
	*writes = b->part[id].writes;
	return b->part[id].mem;
}

int pinparts_on(pinparts_t * b, uint8_t port, uint8_t bit) { return line_at(b, port, bit, 0) != NULL; }

int pinparts_idle(pinparts_t * b, uint8_t port, uint8_t bit, int level) {
	line_t * l = line_at(b, port, bit, 0);
	if (!l || !l->drivable) return 0;
	l->idle = level;
	if (!l->ddr) update(l);
	return 1;
}
