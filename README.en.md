# circuitCad

**English | [日本語](README.md)**

**Draw a circuit, run it, build it on a breadboard, lay out the PCB, and bring up the real board, in one free app made for learning electronics.**

![Demo: DC results on the schematic, the breadboard running, auto-routing and DRC, 3D, the first power-on, and an Arduino sketch in blocks](docs/images/demo-live-en.gif)

[**Download for Windows**](https://github.com/K2EXTER/circuitCad/releases) (early alpha; unzip and run `circuitCad.exe`) · [Project page](https://k2exter.github.io/circuitCad/en/) · [Try parts of it in the browser](https://k2exter.github.io/circuitCad/try/?lang=en)

The four tabs follow the way you build: **Schematic → Prototype → PCB layout → Bench**.

## What it does

- **Simulate on the schematic.** Voltages show as wire colours, currents as arrows. DC, transient, AC, noise, sweeps, Monte Carlo, loop gain, self-heating and more.
- **Build it on a breadboard first.** The Prototype tab plugs your parts into a breadboard, stripboard or perfboard, checks it against the schematic, and runs it when you switch the power on.
- **Run an Arduino with the circuit.** Write the sketch as code or as blocks; it runs with the circuit, serial monitor included.
- **Lay out the board and order it.** Auto-routing, push-and-shove, copper pours, DRC, 3D, checks against JLCPCB / PCBWay / OSH Park rules, Gerber, drill, BOM and placement files.
- **Bring up the board you received.** Soldering order, the first power-on with a safe current limit, measurements and pass/fail, repair.
- **Learn as you go.** Learning paths and lessons that ask you to predict before you simulate, hover help on every control, and errors that say how to fix them.
- **Use it from scripts or an AI agent.** The `ccad` command line (also an MCP server) builds, checks and simulates circuits and returns JSON.

Everything else: the [project page](https://k2exter.github.io/circuitCad/en/) and the full feature list in [docs/features.md](docs/features.md) (Japanese).

| Prototype | Bench |
|---|---|
| ![Parts on a breadboard, power on, LED lit](docs/images/en/prototype.png) | ![The first power-on steps](docs/images/en/bench.png) |

| PCB (41 parts, hand-routed) | 3D |
|---|---|
| ![The mixed-signal demo board](docs/images/en/board.png) | ![3D view of the same board](docs/images/en/view3d.png) |

## Checked against real hardware

A small evaluation board (an LDO, RC filters and three diodes) was designed in circuitCad, ordered from JLCPCB, hand-soldered and measured:

| | Predicted | Measured |
|---|---|---|
| 3.3 V output | 3.299 V | 3.319 V (in spec) |
| RC filter −3 dB | 699 Hz (647–758 Hz from tolerances) | about 691 Hz |
| Diode forward voltage | | 8–23 mV higher than the model, being fixed |

The simulator is also cross-checked against ngspice in CI ([accuracy page](docs/accuracy.md), Japanese). It is being used to build measuring instruments in [Ladder Lab](https://github.com/K2EXTER/ladder-lab).

## Try it in five minutes

1. Unzip the [release](https://github.com/K2EXTER/circuitCad/releases) and run `circuitCad.exe` (SmartScreen: "More info" → "Run anyway").
2. **Settings → Language / 言語 → English.**
3. **File → Open sample circuit → "Make 5V from 12V to light an LED".**
4. **Analysis → Run DC operating point.**
5. Select a resistor, turn on **Auto recalculate** and drag its value.
6. **Learn → Learning path** for the lessons.

## Limitations

- **Windows only for now.** Linux was tried on WSL2 only; macOS builds in CI but nobody has launched it.
- **One real board so far** (2 layers, 18 parts). Start with a small order and check the fabricator's Gerber viewer.
- **Simplified models.** Results can differ from hardware; always check the datasheet. Not for safety-critical designs.
- **The UI and the English text are still being reworked.** Reports of anything confusing are welcome.

## How it is built

Almost all of the code, and the English text, was written by Claude (Claude Code). The maintainer runs it, tests it and decides what to build. Write-up (Japanese): [Zenn](https://zenn.dev/k2exter/articles/d54c59e62156c3).

Build from source with [Rust](https://www.rust-lang.org/): `cargo run -p app --release -- --lang en`. A code map is in [CLAUDE.md](CLAUDE.md) (Japanese). Issues and pull requests in English are welcome ([CONTRIBUTING.md](CONTRIBUTING.md)).

## License

[AGPL-3.0-or-later](LICENSE-AGPL). Copyright (C) 2026 K2EXTER. Versions up to `v0.1.0-alpha.7` were `MIT OR Apache-2.0` ([legacy-licenses/](legacy-licenses/)). The bundled BIZ UDGothic font is under the SIL OFL 1.1; Rust crates are listed in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

Maker and series names are trademarks or registered trademarks of their owners. KYOCERA is a registered trademark of KYOCERA Corporation. TDK is a registered trademark of TDK Corporation. The bundled part models are circuitCad's own equivalent models made from the numbers in published data sheets ([docs/model-policy.md](docs/model-policy.md), Japanese); they are not provided or warranted by the makers.
