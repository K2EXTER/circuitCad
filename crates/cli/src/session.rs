//! Script state and the command table.

use crate::{Out, Res};
use part_lib::PartDef;
use pcb_core::model::Board;
use sch_core::Schematic;
use serde_json::{json, Value};

pub const HELP: &str = "\
Commands (one per line, '#' starts a comment; every answer is one JSON line)

 Schematic
  new                                   empty schematic
  open FILE.schjson / save FILE.schjson
  parts [WORDS]                         search the part library (name, category, description)
  choose [KIND key=value ... [pick=N] [mount=smd|tht] [top=10] [all=1]]
                                        library parts that meet a need, the closest fit first, one of each series (all=1: all): coil l=100u i=1,
                                        cap c=100u v=12, fuse i=1.5 v=12 surge=0.5 over=10, mosfet v=24 i=3 gate=3.3, transistor, diode, zener,
                                        tvs, regulator vin=12 vout=5 i=0.5. Without a kind it lists the kinds and their fields
  part NAME                             pins (number + name) of a library part or a basic type (R C L D LED V I NPN)
  part print NAME FILE.svg              its pads at 1:1 with the pin numbers and a 50 mm scale, to print and lay the real part on
  part import FILE [name=NAME] [subckt=SUB] [pins=A,B,..] [map=1,2,..] [package=PART]
                                        make a library part from a maker's SPICE .subckt (a plain-text file you downloaded):
                                        pins = the symbol's pin names in the subcircuit's node order, map = their pin numbers,
                                        package = a library part whose footprint is borrowed (default TL072, SOIC-8). Encrypted models are refused.
  part import FILE.json [footprint=FILE2.json] [symbol=NAME] [name=NAME]
                                        make a library part from a symbol and a footprint you saved yourself from EasyEDA (Standard: File > EasyEDA
                                        Source), or from KiCad's .kicad_sym / .kicad_mod / a maker's zip for KiCad (no simulation model)
  part draw NAME                        the part's model as a circuit in place of the current one: its pins are the nets of their names. Change it,
                                        then 'part model'. Elements only a model has: add MODEL_V, MODEL_I, MODEL_SW, MODEL_TR, MODEL_D, MODEL_NPN ...
  part model NAME [as=NEW] [values=RON=0.05,VT=2] [unit=1]
                                        the current circuit as a .subckt with the pins of library part NAME (nets named as its pins; {RON} in a value
                                        is the figure of values=). as=NEW keeps it as a library part; unit=1: drawn for unit A of a dual or quad part
  lib [reload]                          the library folder and the number of parts; 'lib reload' reads it again (after part import or editing a file)
  libsync [apply=1] [parts=K1,U1]       the placed parts whose copy is older than the library (a model added or corrected since): listed, and
                                        brought up to date with apply=1 (place, reference and value kept; the copy's pins kept if the library's differ)
  add TYPE [VALUE] [as=REF] [unit=A] [rot=0..3] [at=X,Y]
        TYPE: R C L D LED V I NPN HEADER2 HEADER4 ... or a library part name (see 'parts')
  value REF VALUE                       change the value (a value with spaces, like PULSE(0 5 1m 1u), needs no quotes)
  nc REF.PIN [REF.PIN ...] [remove=1]    pins left unconnected on purpose (an unused output, a pin the data sheet says to leave open): ERC does not ask about them; no pins = the list
  pinnames REF NAME1,NAME2,...          the names of the pins of a pin header (F+,F-,SA,SB,GND): written beside its symbol and, with `board pinlabels`, on the silk (`-` clears)
  simonly REF [off]                     the part is only for the simulation (a test source, a stand-in for the device under test): it is left off the board and the bill of materials
  dnp REF[,REF ...] [off]               not fitted: the pads stay on the board, but the part is not bought, placed or pasted, and the simulation leaves it out (`dnp` alone lists them)
  mpn REF[,REF ...] [NUMBER] [maker=NAME] | mpn REF -   the maker's part number (and the maker) for the bill of materials and the shops' search links; only numbers you have checked
  field REF[,REF ...] NAME=TEXT ...     a column of your own in the bill of materials (`field R1 棚=A3`); `field R1 NAME=` empties it, `field remove NAME` drops the column, `field` lists
  contact REF [at=1m] [release=6m] [bounces=4] [span=1m] | contact REF off
                                        a push button's or slide switch's contact moves in `tran`: closes at `at`, opens at `release` (0 = stays),
                                        bouncing `bounces` times within `span` each time (chatter); `tran` then lists the moments a part goes past
                                        its rating in `peaks` (a coil's kickback on a transistor, an IC pin below GND - 0.5 V or above VCC + 0.5 V)
  net NAME REF.PIN [REF.PIN ...]        connect pins by name; REF.PIN is the pin number or its name (any case; one part of a dual-use name like REFP1/AIN6 is enough)
                                        (GND pins of a part that share a name are all connected)
                                        The net named GND is the 0 V reference: every circuit needs one.
  unnet REF.PIN [REF.PIN ...]           take pins off their nets (labels and wire ends on them removed); the other pins of each net stay joined
  remove REF
  list                                  parts, pins and the net of every pin (of the active sheet)
  sheet [add [NAME] | use N|NAME | name NAME | move REF.. to=N|NAME | tidy [all]]
                                        several sheets: no argument lists them; add makes an empty one (and makes it the active one);
                                        move sends parts (with the net labels on their pins) to another sheet; tidy packs the parts of the
                                        active sheet (or 'tidy all') into compact rows, so that the whole sheet fits one screen. Nets join across
                                        sheets by the same net label or power symbol; add / net / remove / list act on the active sheet
  tidy [REF ...]                        lay the sheet out again: signal left to right, supplies up, ground down (nets unchanged; with REFs only those parts, below the others)
  erc                                   electrical rule check (message + hint). 'ok' only says the command ran:
                                        read 'errors' (or run with --strict, which fails the script on an ERC error)
  spice                                 the SPICE netlist text
 Simulation
  dc [full] [temp=27] [probe=V(out),I(R1)]  operating point: node voltages, element currents (probe= returns only those; temp= every part at that temperature)
                                        (elements inside a library part's macro model are hidden unless 'full')
                                        'ratings' lists parts over / near their package power limit (like the app);
                                        'warnings' also flags an op-amp whose IN+ and IN- differ (saturated output)
                                        'solver' = how it was solved (strategy, iterations, seconds). A circuit with flip-flops lists them in 'memory':
                                        ic=NAME=1,NAME=0 sets their starting states. A latch built from gates has more than one answer:
                                        guess=NET=V,NET=V picks the one near those voltages (like .nodeset); 'dc states' also solves
                                        from other starting points and lists the nets that settle elsewhere ('other_states')
  tran TSTOP [TSTEP] [probe=V(out),I(R1),V(a,b),P(Q1)] [window=T0,T1] [samples=6] [uic] [record=all|probes]
                                        V(a,b) = voltage between two nets, P(part) = power a part takes in (W, with energy_j);
                                        window= adds mean, rms and the integral from T0 to T1 (energy_j, charge_c, i2t_a2s);
                                        a source value may end in DIP(start length [level]) for a mains outage or dip;
                                        starts from the DC operating point (a capacitor starts charged);
                                        add 'uic' to start from zero instead (step responses, oscillators)
                                        record=probes keeps only the probed signals (saves time and memory in a circuit with thousands of
                                        nodes; chosen by itself when the record would pass ten million values, record=all keeps everything)
                                        'ratings' / 'warnings' (second half of the run): resistor rms power, LED peak current,
                                        electrolytic ripple current, op-amp inputs that stay apart (saturation)
                                        heat=1: the transistors warm themselves as the run goes (junction temperature from their power
                                        through the data sheet's Zth or the package's, back into the model: a hot MOSFET takes less
                                        current); T(Q1) is recorded in °C. The junctions start at 27 °C
                                        settle=V(out) [from=20u] [tol=1e-2,1e-3,1e-4]: from the instant `from`, the time until the signal
                                        stays within each tolerance (a fraction of the step) of its final value; also the overshoot. ic= and guess= as in dc
 Maker SPICE models (the zips are the maker's own download, e.g. Murata 'SPICE netlist'; not shipped with the app)
  models [WORDS] [zip=PATH] [size=0603] [diel=X7R] [cmin=1u] [cmax=10u] [vmin=16]
                                        search the models by name; size (inch code), dielectric, capacitance and rating
                                        work for models a maker reader describes (Murata; Nippon Chemi-Con and Nichicon give capacitance and rating only). zip defaults to the ones added in the app.
                                        'models model=PN' prints the subcircuit (alias: murata)
 Models from data sheet readings
  fit FILE.fit.json [pick=PN,..] [write] [dir=DIR]
                                        an equivalent model (diode, BJT, MOSFET) from numbers and graph points read off a
                                        data sheet: answers the .model card, its notes and each reading next to the model's
                                        value (rows, error_pct); 'write' puts it into DIR/<part>.part.json (default: the library).
                                        The file's form: crates/part-lib/fits/*.fit.json (the bundled parts' readings); a family
                                        file (*.family.fit.json: base + variants) gives each version, 'pick' chooses some
  lineup FILE.pdf [series=F.elcap.json] [pick=PN,..|bundle|all] [write] [dir=DIR]
                                        an electrolytic capacitor's lineup table (one row per part number): lists the rows;
                                        'pick' makes those parts with the series' tables (crates/part-lib/elcaps/), 'write' saves
                                        them into DIR (default: the library)
  mlcc FILE.pdf|DIR [store=F.mlcc.json]
                                        Murata's Electrical Characteristics Data of chip ceramic capacitors (a folder: every
                                        PDF in it): self-resonance, ESR, DC bias at 25/50/100 % of the rating and its fit;
                                        'store' writes the E6 rows into the series' table (crates/part-lib/mlccs/)
 Several boards in one project
  diff OLD NEW [drawing=0]              two versions compared, in words: the parts, values and connections of the schematics (.schjson), the
                                        parts, copper, pours and rules of the boards (.pcbjson), or both (.ccproj). `now` = the
                                        session's own. drawing=0 leaves out what is only drawn otherwise. From the shell
                                        `ccad diff OLD NEW` prints lines: git difftool -y -x 'ccad diff' HEAD~1 -- board.ccproj
  project new FILE.ccproj               an empty project of several boards (written again if it is there)
  project add FILE.ccproj NAME [SCH.schjson] [board=B.pcbjson] [copies=N]
                                        a board into it: the session's circuit and board, or the files; a board of
                                        the same name is replaced (its links and 3D place kept)
  project link FILE.ccproj A.J4 B.P1 [cable=MM]
                                        two connectors joined (plugged, or by a cable of MM); answers the check's count
  project check FILE.ccproj             the links between the boards' connectors checked pin by pin (the same net names on both sides,
                                        power not on ground, pins not crossed, a signal not ending in an open pin)
  project bom FILE.ccproj OUT.csv       the parts of all boards counted together (times the copies of each board), one column per board
  project step FILE.ccproj OUT.step     the boards placed in 3D (stacked by their connectors in the app) as one STEP, and what collides
  project dc FILE.ccproj                the whole system's operating point: every linked pin's voltage on each side and the current through it
  project merge FILE.ccproj OUT.schjson the whole system as one schematic (designators R1_main, nets main.SDA, a 0 V source on every linked pin)
 3D body of a part
  shape [TEMPLATE|auto] part=NAME [DIM=mm ...] [dir=DIR] [max=TRIANGLES] [write]
                                        a body from a template (dc_jack, tact, relay, terminal; 'auto' picks by the footprint) as a
                                        SolidCraft script on the part's own pads; with SolidCraft installed it builds the body
                                        ('write' puts it into the part, max= thins it). 'shape' alone lists the templates and their dimensions
 Design help
  calc [KEY NUMBER ...]                 value calculators (led, divider, rc, regulator, buck, boost, opamp, ...): no
                                        arguments lists them with their inputs; the answer has the value, steps, cautions
  ac FSTART FSTOP [ppd=10] [probe=V(out)]
                                        frequency response (needs a source with an AC magnitude, e.g. value V1 \"0 AC 1\"):
                                        gain and phase per decade, -3 dB frequency, phase margin
  sweep REF START STOP [steps=11] [log=1] probe=V(out),I(R1)   (or sweep REF list=1,2,5)
  heat [temp=27] [top=10]               the DC point with every resistor warmed by its own power (a steady state): per part the power, rise, temperature and
                                        change of its value, and the nets that move because of it. thermal REF theta=K/W tc=ppm cth=J/K sets a part's heat resistance / coefficient / capacity; thermal link=Q1:RS1:150 keeps a heat resistance between two parts
  heattran TSTOP parts=Q1,RS1 [couple=Q1:RS1:300 (else the saved links)] [tstep=] [temp=27] [uic] [samples=8]
                                        a transient run whose power (I^2 R, I Vds) becomes temperatures over time: a pulse warms a part less than the
                                        steady state by its time constant (theta cth); couple=A:B:K/W lets two parts warm each other; a resistor's value follows its temperature
  sens probe=V(out) [step=1] [parts=R1,R2 | kinds=R,V,I,C,L] [top=15]
                                        sensitivity: moves each part's value by step % and says how far the probe moves (per_percent,
                                        elasticity), the biggest first; names the parts that decide an accuracy
                                        the DC point for a range of values of one part (a V source, R, C, L): one row per value; the part keeps its value
  worst NET [measure=dc|cutoff|rise|overshoot|settle|final] [tol_r=1] [tol_c=10] [tol_l=10] [tol_v=0] [temp=27] [f=10:1Meg] [tran=10m:10u] [top=8]
                                        worst case: the smallest and largest value of one result with every part at an end of its tolerance (%)
  breadboard                            the schematic on a solderless breadboard: the hole of each lead (a1..j30, rails 上+ 上− 下− 下+), the jumpers,
                                        the supplies off the board, and what the holes join that the schematic does not (problems)
  proto perf|strip [board=akizuki-c] [cols=N] [rows=N] [holes=1] [back=1] [svg=FILE.svg] [face=parts|copper]
                                        the schematic on a perfboard or a stripboard as the app lays it out: each part's holes and
                                        way on, the wires on top, the bare wires (or cuts), what to get, the check and the rules,
                                        the drawing to print (holes=1: mounting holes in the corners kept free)
  mount REF auto|direct|leaded|wired|lands
                                        how a part goes onto a board built by hand (wired: a chip with leads soldered on; lands:
                                        a chip on the copper side across two holes)
  mount REF adapter=DIP<n>|SIP<n> [width=HOLES] [pads=P1,P2,...]
                                        the part on an adapter board: two rows width holes apart (DIP; 3 when not given) or one
                                        row (SIP), pin 1's pad first in pads= (DIP numbering; e.g. a SOT-23 on a DIP6 adapter:
                                        adapter=DIP6 width=2 pads=1,3,5); the pads with no pin stay empty
  pins [export=FILE.h] [check=FILE.ino]   the signals on the microcontroller board's pins (a part's pins or a header's pin names D13, A0,
                                        GPIO2): listed, written as a C header for Arduino (#define PIN_X 13), or a firmware's pin constants
                                        checked against the schematic (findings: a constant on another pin than the schematic has)
  firmware [set toolchain=arduino|pico|ice40|custom folder=DIR board= port= top= pcf= build=CMD flash=CMD]
                                        how the board's firmware is built and loaded (kept with the schematic): the commands of the outside
                                        tools (arduino-cli; cmake + picotool; yosys, nextpnr-ice40, icepack, iceprog; or your own) and the
                                        tools missing on this computer with where to get them
  firmware build|flash|all [dir=BASE]   runs them (the folder is relative to BASE, the current folder by default): the log, and where it
                                        stopped with hints for the errors met most
  adc REF [pos=AIN0] [neg=AIN1] [refp=REFP0] [refn=REFN0] [gain=1] [rate=20] [filter=sinc|low_latency] [chop=0|1]
                                        what an ADC (a part whose model has adc_bits) reads at the DC point: the code from the data sheet's
                                        ideal transfer function, the size of one step (lsb_v) and the code back as a voltage (reads_v); for a
                                        part with the data sheet's noise tables (ADS124S06/08), the noise at that data rate, filter and gain
                                        (rms and p-p, in volts and codes) and the effective and noise-free resolution in bits
  adcmeasure [NAME volts|ohms|amps plus=NET minus=NET | NAME part part=R7] at=V adc=U1 pos=AIN neg=AIN [gain=] [rate=] [filter=] [chop=]
             [when=K1,SW2,R5=10k] [refpos= refneg=]
                                        what the ADCs measure, one way per row, kept with the schematic: under its conditions (a latching relay
                                        set, a switch thrown, REF=VALUE a part's value), with a voltage, resistance or current of value at
                                        between plus and minus (or a part's own value: a sensor), the ADC's reading (a ratio with
                                        refpos/refneg); answers the input, the code, the slope, the noise in the measured unit (rms, p-p) and
                                        the digits that stay still. Without NAME every way is read; adcmeasure remove NAME
  timelog FILE.csv [temp=COLUMN]        a meter's log over time (a clock 10:00:01 or seconds, then readings; columns named by the header):
                                        per column the mean, min, max, p-p, standard deviation, drift per hour (a line fitted against
                                        time) and, against the temperature column, the temperature coefficient (per degree and ppm/degree)
  battery tran=STOP[:STEP] [from=T] [to=T] [node=NET v_min=V]
                                        how long the battery parts last: the average current over from..to of a transient run (default its second
                                        half; take whole periods of an intermittent load), the charge at which node falls under v_min, the hours
  budget [temp=25]                      the power budget of the supply rails at the DC point, as a tree (battery -> 5V -> 3V3): per rail its source,
                                        current, loads, rated current, headroom (what more it can give, and whether the rating, the heat or the rail
                                        above stops it), and a regulator's input, heat, temperature and efficiency
  vary REF V1,V2,... COMMAND [ARGS]     the command once per value of REF (any command: tran, dc, leak ...), the answers in 'runs';
                                        REF gets its value back
  fitvalues REF[=LO:HI] .. \"goal=KIND TARGET LO HI\" .. [series=E24] [tran=10m] [ac=10:1Meg] [apply=1]
                                        part values that meet the goals (the kinds of 'spec'): up to 5 parts moved inside their ranges (without
                                        one, 1/10 to 10 times the value), then rounded to E6 / E12 / E24 / E96 and measured again; apply=1 puts them in
  asbuilt [R1=9.97k ..] [rs=V1:50] [room=18] | asbuilt off
                                        the circuit as it stood on the bench, for comparing with a measurement: the parts' measured values, a
                                        generator's output resistance, the room's temperature; in every analysis until off
  antires [target=0.5] [mount=1n]       bypass capacitors of different values on one net: the peaks where one is a coil and the other still a
                                        capacitor, and what takes them down
  settle [step=50n] [limit=50m] [tol=0.1] [load=R3] [from=zero|dc] [amps=auto|0.1,0.5,1] [vin=V1:9,12,24]
                                        a switching supply solved until its means over whole periods stand still (tol in %, at most 'limit'),
                                        then read over the last periods: output, ripple, frequency, efficiency, the loss of each part; the last
                                        periods become the result of 'tran'. With amps= / vin= the efficiency against the load current, a curve
                                        per input voltage, each point from the settled state of the one before
  soa [temp=27]                         each transistor's voltage and current of the last 'tran' against the safe operating area of its data
                                        sheet: 'used' is the share of the time allowed there (over 1: outside), 'without' the parts with no graph
  supplyplan vin=V1:9,12,24 [load=I1] [full=2] [step=50n] [limit=20m] [short=1|0] [nominal=5] [volts=3] [ripple=1]
                             [eff=80] [overshoot=5] [jump=5] [back=500u]
                                        a supply through its start, 10 / 50 / 100 % of the load, the load and the input jumping and a short of
                                        the output, at each input voltage: a table of passes and fails against the limits (in % of the output)
  leak TSTOP [TSTEP] [from=NET,..] [to=NET,..] [uic]
                                        dirt and moisture on the board: a leak resistor (10 MΩ … 1 kΩ) between the highest-voltage nets and
                                        each transistor's gate / base in a transient of TSTOP; per pair the largest leak that breaks something
                                        (a new over-the-limit finding: junction too hot, current far past the rating), weakest first
  inrush [r=0.1] [tstop=20m]            the current at power-on (the capacitors empty, each supply behind r ohms): per supply the peak, I^2t,
                                        how long it lasts, the DC current, the parts on the way against their rated current, an NTC value
  misuse [reverse=V1] [over=V1:12] [short=NET] [r=0.1] [tstop=1]
                                        mistakes of the user: a supply reversed, raised (over=), an output shorted at its connector; none named =
                                        the usual ones of the sheet. Per mistake the level, the parts newly past their ratings (IC supply pins too),
                                        the fuses that blew in a run from power-on, the supply current before and after, what to add
  poweron [tol_r=5] [tol_v=0] [temp=25] [margin=1.5] [spread=on|off] [measured=12m] [supply=V1]
                                        first power-on of a built board: each supply's current at its printed values, the range a working
                                        board falls in (tolerances, data sheet min / max, self-heating), the current limit to set; measured= judges a reading
  mc NET [measure=dc|cutoff|rise|...] [runs=1000] [seed=1] [tol_r=1] [tol_c=10] [tol_l=10] [temp=27] [f=10:1Meg] [ppd=50] [tran=10m:10u] [lo=] [hi=]
                                        Monte Carlo: parts drawn at random inside their tolerance; mean, std, the 95 % range a few built
                                        boards should land in, a histogram, the parts that matter; lo=/hi= give the share inside the limits
  diagnose NET=V [NET=V ...] [rare] [top=8]
                                        troubleshooting: which single fault explains voltages measured on a circuit that does
                                        not work (every fault solved, ranked by fit and how often it happens), and where to measure next
  psrr NET FSTART FSTOP [supply=V1] [ppd=10]
                                        supply rejection: a 1 V ripple on one DC supply alone (the first one if not named), the share
                                        that reaches NET per decade (dB) and the rejection at 100 Hz, 1 kHz ...; the worst frequency
  nyquist PART FSTART FSTOP [ppd=10] [from=NET] [points=0]
                                        the loop gain (cut at PART, as 'loopgain') as a Nyquist chart: the crossovers as points of T, the point
                                        nearest to -1 and its distance |1+T| (0.5 or more is good), the sensitivity peak in dB
  locus PART FROM TO OUT FSTART FSTOP [in=NET] [n=15] [lin] [ppd=20]
                                        root locus: PART stepped from FROM to TO, the poles of V(OUT)/V(in) at each value (in Hz), the
                                        smallest damping, and the first value where a pole reaches the right half plane (oscillation)
  cmrr NET FSTART FSTOP [plus=V3] [minus=V4] [ppd=10] [tol_r=1] [runs=300]
                                        common-mode rejection of a difference amplifier: the + and - inputs' sources driven apart (Ad) and
                                        together (Acm), CMRR = |Ad/Acm| per decade; tol_r= draws the resistors and gives the spread (0 = none)
  noise OUT[,REF] FSTART FSTOP [ppd=10] [input=V1] [temp=27] [top=8]
                                        thermal / shot noise at net OUT (or the difference OUT,REF): rms over the band,
                                        density per decade, the biggest contributors; input=V1 also refers it to that source
  spec KIND TARGET LO HI [at=Hz]        pass / fail of the last dc / tran / ac answer against a range ('-' = no limit).
                                        'spec' alone lists the kinds (dc_voltage, tran_pp, ac_cutoff, ...)
                                        TARGET: dc_voltage = net name (MID); dc_current = part (D1, amps: 8m 12m);
                                        tran_* / ac_* = signal name as the answer shows it (V(OUT)); at= takes 1k, 10k ...
 Board
  board new [W H]                       empty board (mm), default 60 40
  board import [dry=1] [leave=R3,NET]   parts and nets from the schematic (creates the board if needed); dry=1: only what would change; leave= keeps the board as it is for those
  board pour [net=GND]                  the GND pour of the editor (bottom copper + a via per surface pad); do it BEFORE autoplace: the poured net then drops out of the placement and the parts sit closer
  board stitch [net=GND] [pitch=5] [mode=grid|fence]   stitching vias where the net is poured on two layers (grid over the overlap, or a fence along the edge); do it AFTER route
  board fiducials [d=1.0] [open=3.0] [remove=1]   three pick-and-place marks near the corners (only for machine assembly)
  board nets [sort=length|detour|vias|width|current|open|pads|class] [csv=file]   one row per net: class, length (per layer), detour, vias, widths, current + width it needs, pours, open
  board dim [outline | add X1,Y1 X2,Y2 [dir=aligned|h|v] [offset=2] | remove N | clear]   dimensions kept on the board (DXF and SVG only)
  board forbid [rect=x0,y0,x1,y1 | poly=x,y;x,y;x,y] [layers=top] [tracks=0] [vias=0] [pours=0] [parts=0] | remove N | clear   keep-out areas
  board autoplace
  board move REF X Y [rot=0..3]        put one part at X Y mm (its origin; wiring is not moved)
  board route [net=NAME] [lead=MM] [bridge=0]   (neighbouring pads of one part and net, e.g. two LX pins, are strapped into one piece first; bridge=0 leaves that out)
                                         when connections stay open the nets settle among themselves who gives way (negotiate=0: not)
  board drc
  board accept WORDS reason=\"...\" [at=x,y] [fab=ID] | board accept clear [WORDS] | board accept   findings that may stay, each with its reason: they leave the lists and counts of board drc and board check until they change
  board status
  board currents [tran] [from=F] [widen]  take the net currents (DC point, or with tran the RMS of the settled part of the last tran), show the track width each needs, optionally thicken thin tracks
  board thermal                         thermal vias in the heat pads that lack them (QFN / ESOP exposed pads): a grid of 0.3 mm vias inside the pad;
                                        pour the back (board pour) first so that they join copper there
  board roundpads [r=0.25]              round the corners of the sharp rectangular SMD pads (r x the shorter side): more room between
                                        fine-pitch pads for the DRC, the pours and the Gerber files
  board postlayout on|off               dc/tran/ac/noise also see the copper resistance of the board (post-layout simulation)
  board check [fab=jlcpcb|pcbway|oshpark|standard]
                                        the pre-order check of the app: ready true/false, and every error / warning / note with the reason
                                        and the place (also: board no longer matches the schematic, copper drop, price tier of the fab)
  board picture [layer=top|bottom|inner1] [rect=x0,y0,x1,y1] [px=1600] [net=A,B] [part=R1,U2] [names=1] [marks=1] [others=1] [finish=1] [ghost=A,B] [ghostguard=A:GRDA] [out=FILE.png]
                                        a PNG of one copper layer to LOOK at (over MCP it comes back as an image): grid with mm numbers, nets in colours, net names, numbered DRC findings and open
                                        connections, shadows of how the router would wire a net; use rect= to zoom (a small rect gives more pixels per mm)
  board net NAME                        what the board has of a net: its pads (places), tracks per layer (length, widths), vias, pours, open connections
  board track add x1,y1 x2,y2 ... [layer=top] [width=0.25] [net=NAME]   lay a track through the points; with net= it is taken back unless it ends on that net (a short or a floating track is refused)
  board track remove net=NAME [layer=top] [vias=1] | rect=x0,y0,x1,y1 | index=N
  board via add x,y [net=NAME] [dia=0.6] [drill=0.3] / board via remove x,y [r=0.3]
  board zones [merge|bake] [small=1|0]              the pours as lists of shapes that add and shapes that take away; merge joins overlapping pours of a net, bake turns the shapes into final corners
  board keepout layer=inner1 [net=NET] rect=x0,y0,x1,y1 | circle=x,y,r | pad=J3E,J3F [margin=1.0]   a hole in the pours of a layer (clear: board keepout clear layer=...)
  board guard net=A guard=GRDA          guard tracks on both sides of a sense net's top tracks; board copper net=DRN rect=... patches of copper; board nudge moves small parts to open a route; board layers 4; board class ...
  board save FILE.pcbjson / board open FILE.pcbjson
  board shopping [boards=N] [spare=0] [file=PATH]  what to buy: per value and footprint the quantity (qty), spares of chip R/C/L/LED (spare, 2 or a tenth; spare=0 off), their sum (buy) and, for each shop (akizuki, digikey, lcsc), the part number if the library part has one, else a search link
  board assembly [F.svg]  the order of hand soldering (lowest body first) with the orientation marks (pin 1, cathode K, + of an electrolytic); with a file, the printable assembly sheet (the drawing and a list with a box to tick)
  board printcheck F.svg [side=top|bottom]  the pads and holes at full size on white with a 50 mm scale, to print at 100 % and lay the real parts on (does each footprint fit its part?)
  board paste [shrink=0.05] [cover=65] [thick=0.12] [off=J1,J2] [on=J1]   the solder paste stencil: its numbers, the parts without paste, how many openings, the ones too small for the steel
  board text add TEXT X Y [kind=qr|barcode|picture] [size=] [rot=] [side=] [invert=1] [copper=1]   letters, a QR code, a bar code (CODE128) or a picture (TEXT = a PNG file) in the silk; copper=1: letters of bare copper; also text set N / remove N / list
  board panel [cols=2] [rows=2] [cut=vcut|bites] [gap=2] [rails=none|x|y|xy] [rail=5] [fiducials=1] [tooling=2] | off   several boards in one sheet (V-grooves, or tabs with mouse bites), with rails; board fab then writes NAME_panel.* too
  board fab DIR                         Gerber (with the solder paste), drill, BOM, placement and the zip (and those of the panel)
";

/// The keys of a `.schjson` that belong to the app, not to the circuit (`specs`: the spec table, `bench`: measured curves,
/// `tolerances`: the variation analysis's part tolerances, `analysis`: the transient / AC settings, and the prototype tab's: the battery
/// settings, the layouts moved by hand, the board's size and mounting holes (`proto` reads these two), the sketches).
const EXTRA_KEYS: [&str; 13] = ["specs", "bench", "tolerances", "analysis", "battery", "breadboard", "stripboard", "strip_size", "strip_stock", "strip_mount_holes", "sketches", "sketch_real", "sketch_blocks"];

pub struct Session {
    pub sch: Schematic,
    /// The parts, shared with the sessions made from the same library (`with_library`) until a command changes them
    /// (`Arc::make_mut`: copied then).
    pub lib: std::sync::Arc<Vec<PartDef>>,
    /// The folder the library was read from (`lib reload` reads it again).
    pub lib_dir: std::path::PathBuf,
    pub board: Option<Board>,
    /// The board before a fault was put into it (`board break`) with what the checks found then, and what was done.
    pub(crate) broken: Option<(pcb_core::breakage::Health, pcb_core::breakage::Injected)>,
    /// Where the next part goes: (x, y, tallest part of the row).
    pub cursor: (i32, i32, i32),
    /// What the app keeps next to the circuit in a `.schjson` (the spec table, bench recordings, tolerances): this tool does not
    /// use them, but `save` writes them back so that opening and saving a file loses nothing. Cleared by `new`.
    pub(crate) extras: serde_json::Map<String, Value>,
    pub lib_errors: Vec<String>,
    /// `--strict`: an ERC error stops the script (and `dc`, `tran`, `board import` refuse to run on a sheet with ERC errors).
    pub strict: bool,
    /// The latest analysis answers, which `spec` reads. Any edit of the schematic clears them.
    pub last_dc: Option<sim_core::DcResult>,
    pub last_tran: Option<sim_core::TranResult>,
    /// The last `heattran` run's time points and each part's power at them (for `board heatmap tran= power=circuit`).
    pub last_heat_power: Option<(Vec<f64>, Vec<(String, Vec<f64>)>)>,
    pub last_ac: Option<sim_core::AcResult>,
    /// The last `leak` check (for `board leakmap`).
    pub last_leak: Option<sim_core::leakage::LeakReport>,
    /// `board postlayout on`: analyses add the board's copper resistance in series with the pads.
    pub post_layout: bool,
    /// `asbuilt`: the measured values, the sources' output resistance and the room's temperature, in every analysis.
    pub(crate) asbuilt: sim_core::asbuilt::AsBuilt,
    /// `sheet name` given while the circuit still has one sheet: the name sheet 1 gets when `sheet add` makes the second.
    pub(crate) first_sheet_name: Option<String>,
}

pub fn split_words(line: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Split `key=value` words from the positional ones.
pub fn options(words: &[String]) -> (Vec<String>, Vec<(String, String)>) {
    let mut pos = vec![];
    let mut kv = vec![];
    for w in words {
        match w.split_once('=') {
            Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic() || c == '_') => kv.push((k.to_ascii_lowercase(), v.to_string())),
            _ => pos.push(w.clone()),
        }
    }
    (pos, kv)
}

pub fn opt<'a>(kv: &'a [(String, String)], key: &str) -> Option<&'a str> {
    kv.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

pub fn obj(v: Value) -> Out {
    match v {
        Value::Object(m) => m,
        _ => Out::new(),
    }
}

/// The command of `HELP` nearest to a mistyped one: one or two letters off, or the start of one ("simon" for "simonly").
pub(crate) fn suggest_command(word: &str) -> Option<String> {
    let w = word.to_ascii_lowercase();
    let mut names: Vec<&str> = HELP
        .lines()
        .filter_map(|l| l.strip_prefix("  ").filter(|r| !r.starts_with(' ')))
        .flat_map(|r| r.split(" / ").filter_map(|part| part.split_whitespace().next()))
        .filter(|n| n.chars().all(|c| c.is_ascii_lowercase() || c == '_') && !n.is_empty())
        .collect();
    names.dedup();
    let best = names.iter().map(|n| (edit_distance(&w, n), *n)).min_by_key(|(d, _)| *d)?;
    let near = best.0 <= if w.len() <= 4 { 1 } else { 2 };
    if near {
        return Some(best.1.to_string());
    }
    names.iter().find(|n| w.len() >= 3 && n.starts_with(w.as_str())).map(|n| n.to_string())
}

fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

impl Session {
    pub fn new(lib_dir: Option<std::path::PathBuf>) -> Self {
        let dir = lib_dir.unwrap_or_else(part_lib::default_dir);
        // like the app: the bundled parts are copied to the library folder the first time
        let _ = part_lib::install_examples(&dir);
        let (lib, lib_errors) = part_lib::load_library(&dir);
        Self::with_library(dir, lib, lib_errors)
    }

    /// A session on a library already read from `dir` (the tests read it once for all the scripts that do not write parts).
    pub fn with_library(lib_dir: std::path::PathBuf, lib: impl Into<std::sync::Arc<Vec<part_lib::PartDef>>>, lib_errors: Vec<String>) -> Self {
        let lib = lib.into();
        Session { sch: Schematic::default(), lib, lib_dir, board: None, broken: None, cursor: (8, 8, 0), extras: serde_json::Map::new(), lib_errors, strict: false, last_dc: None, last_tran: None, last_heat_power: None, last_ac: None, last_leak: None, post_layout: false, asbuilt: Default::default(), first_sheet_name: None }
    }

    pub fn run(&mut self, w: &[String]) -> Res {
        let args = &w[1..];
        // an answer about the old circuit must not be judged against a new target
        if matches!(w[0].to_ascii_lowercase().as_str(), "new" | "open" | "add" | "value" | "net" | "unnet" | "remove" | "sheet") {
            (self.last_dc, self.last_tran, self.last_ac, self.last_leak) = (None, None, None, None);
        }
        if matches!(w[0].to_ascii_lowercase().as_str(), "new" | "open" | "import_ltspice" | "import_kicad") || w.len() > 1 && w[0].eq_ignore_ascii_case("part") && w[1].eq_ignore_ascii_case("draw") {
            self.first_sheet_name = None;
            self.asbuilt = Default::default();
        }
        match w[0].to_ascii_lowercase().as_str() {
            "new" => {
                self.sch = Schematic::default();
                self.cursor = (8, 8, 0);
                self.extras.clear();
                Ok(obj(json!({})))
            }
            "open" => {
                let f = args.first().ok_or("open FILE.schjson | FILE.ccproj (a project of one board: its schematic and its board)")?;
                let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
                let mut v: Value = serde_json::from_str(&text).map_err(|e| format!("{f}: {e}"))?;
                // a project of one board (`.ccproj`, format 1): its schematic, and its board as the session's board
                if v.get("schematic").is_some() && v.get("designs").is_none() {
                    let board: Option<Board> = v.get("board").cloned().map(serde_json::from_value).transpose().map_err(|e| format!("{f}: the board could not be read: {e}"))?;
                    let has_board = board.is_some();
                    if board.is_some() {
                        self.board = board;
                    }
                    v = v["schematic"].take();
                    self.extras.clear();
                    self.sch = serde_json::from_value(v).map_err(|e| format!("{f}: {e}"))?;
                    self.cursor = self.cursor_below();
                    return Ok(obj(json!({"parts": self.sch.components.iter().filter(|c| !c.kind.is_power_symbol()).count(), "board": has_board})));
                }
                // the app keeps its spec table, bench recordings and tolerances in the same file: set aside, written back by `save`
                self.extras.clear();
                if let Value::Object(m) = &mut v {
                    for key in EXTRA_KEYS {
                        if let Some(x) = m.remove(key) {
                            self.extras.insert(key.to_string(), x);
                        }
                    }
                }
                self.sch = serde_json::from_value(v).map_err(|e| format!("{f}: {e}"))?;
                self.cursor = self.cursor_below();
                Ok(obj(json!({"parts": self.sch.components.iter().filter(|c| !c.kind.is_power_symbol()).count()})))
            }
            "import_ltspice" => {
                let f = args.first().ok_or("import_ltspice FILE.asc   (an LTspice schematic; the parts are laid out again, the nets kept as net names; symbols are looked for next to the file and in LTspice's library)")?;
                let imp = part_lib::ltspice_import::import_file(std::path::Path::new(f), &self.lib)?;
                self.sch = imp.sch;
                self.extras.clear();
                self.cursor = self.cursor_below();
                (self.last_dc, self.last_tran, self.last_ac) = (None, None, None);
                Ok(obj(json!({"parts": imp.basic + imp.custom, "plain_or_library_parts": imp.basic, "parts_without_model": imp.custom, "directives": imp.directives, "notes": imp.notes})))
            }
            "import_kicad" => {
                let f = args.first().ok_or("import_kicad FILE.kicad_sch   (a KiCad 6+ schematic; the parts are laid out again, the nets kept as net names)")?;
                let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
                let k = part_lib::kicad_sch::parse_schematic(&text)?;
                let imp = part_lib::kicad_import::import(&k);
                self.sch = imp.sch;
                self.extras.clear();
                self.cursor = self.cursor_below();
                (self.last_dc, self.last_tran, self.last_ac) = (None, None, None);
                Ok(obj(json!({"parts": imp.basic + imp.custom, "plain_parts": imp.basic, "parts_from_kicad_symbols": imp.custom, "nets": k.nets.len(), "notes": imp.notes})))
            }
            "save" => {
                let f = args.first().ok_or("save FILE.schjson")?;
                let mut v = serde_json::to_value(&self.sch).map_err(|e| e.to_string())?;
                if let Value::Object(m) = &mut v {
                    m.extend(self.extras.clone());
                }
                let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
                std::fs::write(f, text).map_err(|e| format!("{f}: {e}"))?;
                Ok(obj(json!({"file": f})))
            }
            "parts" => Ok(self.parts(args)),
            "choose" => self.choose(args),
            "part" if args.first().is_some_and(|a| a.eq_ignore_ascii_case("import")) => self.part_import(&args[1..]),
            "part" if args.first().is_some_and(|a| a.eq_ignore_ascii_case("draw")) => self.part_draw(&args[1..]),
            "part" if args.first().is_some_and(|a| a.eq_ignore_ascii_case("model")) => self.part_model(&args[1..]),
            "part" => self.part(args),
            "lib" => self.lib_cmd(args),
            "sheet" => self.sheet(args),
            "sweep" => self.sweep(args),
            "sens" => self.sens(args),
            "add" => self.add(args),
            "value" => self.set_value(args),
            "simonly" => self.sim_only(args),
            "dnp" => self.dnp(args),
            "mpn" => self.mpn(args),
            "field" => self.field(args),
            "contact" => self.contact(args),
            "shop" => self.shop(args),
            "footprint" => self.footprint(args),
            "pinnames" => self.pin_names(args),
            "net" => self.net(args),
            "nc" => self.nc(args),
            "companions" => self.companions(args),
            "remove" => self.remove(args),
            "list" => Ok(self.list()),
            "erc" => self.erc(),
            "tidy" => self.tidy(&args),
            "coverage" => self.coverage(),
            "heat" => self.heat(args),
            "heattran" => self.heattran(args),
            "heatsweep" => self.heatsweep(args),
            "thermal" => self.thermal(args),
            "spice" => Ok(obj(json!({"text": sch_core::to_spice(&self.sch, "ccad")}))),
            "dc" => self.dc(args),
            "tran" => self.tran(args),
            "ac" => self.ac(args),
            "noise" => self.noise(args),
            "zout" => self.zout(args),
            "psrr" => self.psrr(args),
            "cmrr" => self.cmrr(args),
            "diagnose" => self.diagnose(args),
            "loopgain" => self.loopgain(args),
            "pz" => self.pz(args),
            "nyquist" => self.nyquist(args),
            "locus" => self.locus(args),
            "worst" => self.worst(args),
            "poweron" => self.poweron(args),
            "battery" => self.battery(args),
            "budget" => self.budget(args),
            "supplynoise" => self.supplynoise(args),
            "filterres" => self.filterres(args),
            "fitvalues" => self.fitvalues(args),
            "asbuilt" => self.asbuilt(args),
            "antires" => self.antires(args),
            "settle" => self.settle(args),
            "supplyplan" => self.supplyplan(args),
            "loopsw" => self.loopsw(args),
            "soa" => self.soa(args),
            "inrush" => self.inrush(args),
            "leak" => self.leak(args),
            "unnet" => self.unnet(args),
            "vary" => self.vary(args),
            "misuse" => self.misuse(args),
            "breadboard" => self.breadboard(args),
            "proto" => self.proto(args),
            "mount" => self.mount(args),
            "pins" => self.pins(args),
            "firmware" => self.firmware(args),
            "libsync" => self.libsync(args),
            "adc" => self.adc(args),
            "adcmeasure" => self.adc_measure(args),
            "timelog" => self.time_log(args),
            "mc" => self.mc(args),
            "thd" => self.thd(args),
            "models" | "murata" => self.models(args),
            "fit" => self.fit(args),
            "lineup" => self.lineup(args),
            "mlcc" => self.mlcc(args),
            "shape" => self.shape(args),
            "project" => self.project(args),
            "diff" => self.diff(args),
            "calc" => self.calc(args),
            "spec" => self.spec(args),
            "req" => self.req(args),
            "board" => self.board_cmd(args),
            "help" => Ok(obj(json!({"text": HELP}))),
            other => Err(match suggest_command(other) {
                Some(c) => format!("unknown command '{other}': did you mean '{c}'? (try 'help')"),
                None => format!("unknown command '{other}' (try 'help')"),
            }),
        }
    }

    /// A cursor below everything already on the sheet (after `open`).
    pub(crate) fn cursor_below(&self) -> (i32, i32, i32) {
        let y = self.sch.components.iter().flat_map(|c| c.pins()).map(|(_, p)| p.1).max().unwrap_or(0);
        (8, y + 14, 0)
    }
}
