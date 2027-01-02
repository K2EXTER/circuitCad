//! Schematic data model, netlist extraction, ERC and SPICE export.
//! Coordinates are integer grid steps, so connectivity is exact.

mod netlist;
pub mod flow;
pub mod contact;
mod ngspice;
mod ngspice_digital;
mod backannotate;
mod renumber;
mod bus;
mod noconnect;
mod programming;
mod requirements;
mod hierarchy;
pub mod child_sheet;
pub mod diff;
mod sheets;
mod spice;
mod pinkind;
mod companions;
mod review;
pub mod logic_levels;
pub mod roles;
pub use pinkind::PinKind;
pub mod system;
pub mod harness;
pub mod breadboard;
pub mod stripboard;
pub mod perfboard;
pub mod section_plan;
pub mod mount;
pub mod rooms;
pub mod value;
pub mod strip_edit;
pub mod strip_print;
pub mod build_order;
pub mod pindefs;
pub mod firmware;
pub mod adc_measure;
pub mod model_read;
pub mod model_sheet;
pub mod pin_plan;
pub mod tidy;
mod wire_join;
pub mod symbol_shapes;
pub mod symbol_art;
pub mod glyphs;
pub mod package_power;
pub mod zth;
pub mod soa;
pub use backannotate::BackAnnotation;
pub use bus::{bus_member, bus_members, is_bus_label, parse_bus};
pub use hierarchy::{flat_refdes, Instance, PartPlace, PortDir, SheetPort, SubRef};
pub use sheets::{sheet_of, Sheet, SHEET_STRIDE};
pub use design_spec::{matches_name, DesignSpec, KeepApart, NetRule, PlaceGroup, ROLES};

pub use netlist::{erc, extract, has_ground, net_at, net_parts_at, Net, NetParts, PinRef, Problem, Severity, NO_GROUND};
pub use ngspice::{find_ngspice, ngspice_examples, NGSPICE_MISSING};
pub use spice::{node as spice_node, split_dip, to_spice, to_spice_for, Dialect};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Pt = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Resistor,
    Capacitor,
    Inductor,
    Diode,
    Led,
    /// DC voltage source: pin 1 is +, pin 2 is -.
    VSource,
    /// NPN transistor: pins C, B, E.
    Npn,
    /// Pin header with `n` pins in a column.
    Header(u8),
    /// Library part with its own symbol (see `Component::custom`).
    Custom,
    /// Ground symbol (net GND).
    Ground,
    /// Power symbol; the value is the net name (VCC, +5V, ...).
    Power,
    /// Current source, for the simulation only (a test load, a bias current, a light-driven current): a positive value pushes
    /// current out of pin + into the circuit, and it comes back in at pin -, the way a battery's current flows. It is placed as
    /// simulation-only (no part on the board).
    ISource,
    /// Potentiometer (a variable resistor with a knob): pins 1 and 3 are the ends of the track, 2 the wiper. The value is the
    /// whole resistance, and `POS=30` how far the knob is turned (percent from pin 1 to pin 3; 50 when left out): see `pot_position`.
    Pot,
}

/// How far a potentiometer's knob is turned, 0 (the wiper at pin 1) to 1 (at pin 3), from its value (`10k POS=30`; the middle
/// when it does not say).
pub fn pot_position(value: &str) -> f64 {
    value
        .split_whitespace()
        .find_map(|w| {
            let (k, v) = w.split_once('=')?;
            k.eq_ignore_ascii_case("POS").then(|| v.trim_end_matches('%').parse::<f64>().ok()).flatten()
        })
        .map(|p| (p / 100.0).clamp(0.0, 1.0))
        .unwrap_or(0.5)
}

/// What is left of a potentiometer's track between the wiper and an end turned all the way to it (the contact and the end of
/// the track): a share of the whole resistance, so the wiper never shorts to the end.
pub const POT_END_SHARE: f64 = 0.005;

/// The two halves of a potentiometer's track for the knob at `pos` (0..1): (pin 1 to the wiper, the wiper to pin 3) in ohms, for
/// the whole resistance `total`. Neither goes below the end resistance (`POT_END_SHARE`).
pub fn pot_split(total: f64, pos: f64) -> (f64, f64) {
    let p = pos.clamp(0.0, 1.0);
    let end = total * POT_END_SHARE;
    ((total * p).max(end), (total * (1.0 - p)).max(end))
}

/// The value of a potentiometer with its knob at `pos` (0..1): `value` with its `POS=` set (written in whole percent).
pub fn with_pot_position(value: &str, pos: f64) -> String {
    let mut words: Vec<String> = value.split_whitespace().filter(|w| !w.split_once('=').is_some_and(|(k, _)| k.eq_ignore_ascii_case("POS"))).map(String::from).collect();
    if words.is_empty() {
        words.push(Kind::Pot.default_value().into());
    }
    words.push(format!("POS={}", (pos.clamp(0.0, 1.0) * 100.0).round() as i64));
    words.join(" ")
}

impl Kind {
    pub const PALETTE: &'static [Kind] = &[
        Kind::Resistor,
        Kind::Capacitor,
        Kind::Inductor,
        Kind::Diode,
        Kind::Led,
        Kind::VSource,
        Kind::ISource,
        Kind::Pot,
        Kind::Npn,
        Kind::Header(2),
        Kind::Header(4),
        Kind::Ground,
        Kind::Power,
    ];

    pub fn label(self) -> String {
        match self {
            Kind::Resistor => "抵抗".into(),
            Kind::Capacitor => "コンデンサ".into(),
            Kind::Inductor => "コイル".into(),
            Kind::Diode => "ダイオード".into(),
            Kind::Led => "LED".into(),
            Kind::VSource => "電源".into(),
            Kind::ISource => "電流源".into(),
            Kind::Pot => "ボリューム (可変抵抗)".into(),
            Kind::Npn => "NPNトランジスタ".into(),
            Kind::Header(n) => format!("ヘッダ {n}P"),
            Kind::Custom => "ライブラリ部品".into(),
            Kind::Ground => "GND".into(),
            Kind::Power => "電源ネット(VCC等)".into(),
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Resistor => "R",
            Kind::Capacitor => "C",
            Kind::Inductor => "L",
            Kind::Diode | Kind::Led => "D",
            Kind::VSource => "V",
            Kind::ISource => "I",
            Kind::Pot => "VR",
            Kind::Npn => "Q",
            Kind::Header(_) => "J",
            Kind::Custom => "U",
            Kind::Ground | Kind::Power => "#PWR",
        }
    }

    pub fn default_value(self) -> &'static str {
        match self {
            Kind::Resistor => "10k",
            Kind::Capacitor => "100n",
            Kind::Inductor => "10u",
            Kind::Diode => "1N4148",
            Kind::Led => "LED",
            Kind::VSource => "5",
            Kind::ISource => "1m",
            Kind::Pot => "10k",
            Kind::Npn => "2N3904",
            Kind::Header(_) => "Conn",
            Kind::Custom => "",
            Kind::Ground => "GND",
            Kind::Power => "VCC",
        }
    }

    /// Default PCB footprint name ("" for symbols that are not real parts).
    pub fn default_footprint(self) -> String {
        match self {
            Kind::Resistor => "R_0805".into(),
            Kind::Capacitor => "C_0805".into(),
            Kind::Inductor => "L_0805".into(),
            Kind::Diode => "D_SOD-123".into(),
            Kind::Led => "LED_0805".into(),
            Kind::VSource => "PinHeader_1x2_PM".into(),
            Kind::Npn => "SOT-23".into(),
            Kind::Pot => "Pot_1x3_P2.54".into(),
            Kind::Header(n) => format!("PinHeader_1x{n}"),
            Kind::Custom | Kind::Ground | Kind::Power | Kind::ISource => String::new(),
        }
    }

    /// The through-hole footprint of a basic part (leads through holes, as the parts plugged into a breadboard): for a board
    /// soldered by hand with the same parts. None for kinds that have no such footprint here (a coil, the symbols).
    pub fn lead_footprint(self) -> Option<&'static str> {
        match self {
            Kind::Resistor => Some("R_Axial_10.16"),
            Kind::Capacitor => Some("C_Disc_5.08"),
            Kind::Diode => Some("D_DO-35_7.62"),
            Kind::Led => Some("LED_5mm"),
            Kind::Npn => Some("TO-92"),
            _ => None,
        }
    }

    pub fn is_power_symbol(self) -> bool {
        matches!(self, Kind::Ground | Kind::Power)
    }

    /// Pins as (name, local offset) before rotation.
    pub fn pins(self) -> Vec<(String, Pt)> {
        let p = |n: &str, x, y| (n.to_string(), (x, y));
        match self {
            Kind::Resistor | Kind::Capacitor | Kind::Inductor => vec![p("1", -2, 0), p("2", 2, 0)],
            Kind::Diode | Kind::Led => vec![p("A", -2, 0), p("K", 2, 0)],
            Kind::VSource | Kind::ISource => vec![p("+", 0, -2), p("-", 0, 2)],
            Kind::Npn => vec![p("C", 2, -2), p("B", -2, 0), p("E", 2, 2)],
            // the wiper comes out of the middle of the track, on the side the arrow points from
            Kind::Pot => vec![p("1", -2, 0), p("2", 0, -2), p("3", 2, 0)],
            Kind::Header(n) => (0..n as i32).map(|i| (format!("{}", i + 1), (2, 2 * i))).collect(),
            Kind::Custom => vec![],
            Kind::Ground | Kind::Power => vec![p("1", 0, 0)],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub refdes: String,
    pub kind: Kind,
    pub value: String,
    pub pos: Pt,
    /// Quarter turns clockwise on screen (0..=3).
    pub rot: u8,
    /// PCB footprint; empty means the kind's default.
    #[serde(default)]
    pub footprint: String,
    /// Symbol definition for `Kind::Custom` parts (embedded, so the file is self-contained).
    #[serde(default)]
    pub custom: Option<CustomSymbol>,
    /// Only for the simulation (a test source, the stand-in for a device under test): the part is not put on the board, and the
    /// board's shopping list and bill of materials do not have it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sim_only: bool,
    /// What each pin of a pin header is for (the signal name written beside the pin of the symbol, and on the board's silk);
    /// pin 1 first. Empty or short: the pins without a name are left unlabelled. The wiring and the netlist do not use it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pin_names: Vec<String>,
    /// Heat resistance (K/W) from the part to the surroundings, for the self-heating run; 0 = a guess from the package.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub theta: f64,
    /// Temperature coefficient of a resistor (ppm/K) for the self-heating run; 0 = the model's own (`TC=`), or none.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub tc_ppm: f64,
    /// Heat capacity (J/K) of the part and the copper it warms, for the temperature-over-time run; 0 = none given.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub cth: f64,
    /// Highest temperature (°C) the part may reach (a semiconductor's junction, a resistor's element), for the temperature check
    /// after the self-heating run; 0 = the library part's rating, else a guess from the kind of part.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub t_max: f64,
    /// Transient heat resistance as Foster stages `[R K/W, τ s]` (from the data sheet's Zth curve), for the temperature-over-time run;
    /// empty = the library part's, else one stage (θ with the heat capacity `cth`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zth: Vec<[f64; 2]>,
    /// Heat resistance (K/W) from the junction or element to the part's case (θjc): the part of `theta` that the board copper and a
    /// heat sink cannot help, as they only work from the case outwards; 0 = the library part's, else a guess (a share of θ).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub theta_jc: f64,
    /// A heat sink on the part's case: its heat resistance (K/W) from the case to the air, the mounting (grease, pad) included;
    /// 0 = none.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub heatsink: f64,
    /// A sheet symbol: this part stands for another sheet (see `hierarchy.rs`); its reference designator is the instance name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<SubRef>,
    /// Where to buy this very part: shop id ("akizuki", "digikey", "lcsc") -> the shop's own part number. For a plain resistor or
    /// capacitor (which has no library part to carry one); it wins over the numbers of the library part. See `shop_numbers`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub shops: std::collections::BTreeMap<String, String>,
    /// Who makes the part that is bought, and the maker's own part number: for the bill of materials and the shopping list.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub maker: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mpn: String,
    /// Columns of the person's own in the bill of materials (a shelf number, a tolerance, a remark): name -> text. An empty text keeps the
    /// box on the part's settings and prints nothing. `check_field_name` says which names can be used.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub fields: std::collections::BTreeMap<String, String>,
    /// Not fitted ("DNP"): its place is on the board, but nothing is bought, pasted or soldered there. The simulation leaves it out
    /// as well, so that it runs the board as it is built.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dnp: bool,
    /// How this part goes onto a board built by hand (a stripboard, a perfboard, a breadboard), chosen by the person; None: from its
    /// footprint (`mount::mount_of`). See `mount::mount_for`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mount: Option<mount::MountChoice>,
    /// An adapter board chosen by the person, with the pad each pin sits on (a 3-lead SOT-23 on pads 1, 3, 5 of a DIP 6 adapter); it
    /// wins over `mount`. See `mount::mount_for`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter: Option<mount::AdapterSpec>,
    /// A pin header drawn in two columns (the odd pins on the left, the even ones on the right: `header2_pins`), set when its rows
    /// are chosen as two. A header of before (one column, even with a 2-row footprint) keeps its pins where they were.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub two_columns: bool,
    /// How a switch's contact moves in a transient run (closes, opens, bounces): `contact.rs`. `None`: it stays at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<contact::ContactMotion>,
}

impl Schematic {
    /// The parts that are not fitted (`Component::dnp`), of every sheet.
    pub fn unfitted(&self) -> Vec<String> {
        self.flat().components.iter().filter(|c| c.dnp).map(|c| c.refdes.clone()).collect()
    }

    /// What is written on the parts for buying them, of those that have any: (reference designator, maker, maker's number, own fields).
    pub fn maker_numbers(&self) -> Vec<Bought> {
        let all = self.flat().components.iter().map(|c| (c.refdes.clone(), c.maker.trim().to_string(), c.mpn.trim().to_string(), c.filled_fields())).collect::<Vec<_>>();
        all.into_iter().filter(|(_, maker, mpn, fields)| !maker.is_empty() || !mpn.is_empty() || !fields.is_empty()).collect()
    }

    /// The names of the own fields used on any sheet, in order: every part offers a box for each.
    pub fn field_names(&self) -> std::collections::BTreeSet<String> {
        self.components.iter().chain(self.sheets.iter().flat_map(|s| &s.components)).flat_map(|c| c.fields.keys().cloned()).collect()
    }

    /// Takes the own field `name` off every part of every sheet.
    pub fn remove_field(&mut self, name: &str) {
        for c in self.components.iter_mut().chain(self.sheets.iter_mut().flat_map(|s| &mut s.components)) {
            c.fields.remove(name);
        }
    }
}

/// (reference designator, maker, maker's number, own fields) of a part, for the board's bill of materials.
pub type Bought = (String, String, String, std::collections::BTreeMap<String, String>);

impl Component {
    /// The own fields that say something.
    pub fn filled_fields(&self) -> std::collections::BTreeMap<String, String> {
        self.fields.iter().map(|(k, v)| (k.clone(), v.trim().to_string())).filter(|(_, v)| !v.is_empty()).collect()
    }
}

/// The name of an own field as it is kept, or why it cannot be one: a column the lists already have would be read twice (an assembly
/// service finds its columns by name).
pub fn check_field_name(name: &str) -> Result<String, String> {
    const TAKEN: &[&str] = &[
        "comment", "value", "designator", "footprint", "lcsc part #", "manufacturer", "mpn", "qty", "spare", "buy", "akizuki part #", "akizuki link", "digikey part #", "digikey link", "lcsc link",
        "部品", "値", "フットプリント", "合計", "メーカー", "メーカーの型番", "店の型番", "メモ",
    ];
    let name = name.trim();
    if name.is_empty() {
        return Err("欄の名前が空です。「棚番号」「許容差」のような名前を入れてください".into());
    }
    if name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("欄の名前は、改行なしの 40 文字までにしてください".into());
    }
    if TAKEN.contains(&name.to_lowercase().as_str()) {
        return Err(format!("「{name}」は部品表にもうある列の名前です。別の名前にしてください"));
    }
    Ok(name.to_string())
}

impl Component {
    /// The shop part numbers of this part: those of its library part, overridden by the ones set on the part itself.
    pub fn shop_numbers(&self) -> std::collections::BTreeMap<String, String> {
        let mut m = self.custom.as_ref().map(|s| s.shops.clone()).unwrap_or_default();
        for (k, v) in &self.shops {
            if v.trim().is_empty() {
                m.remove(k);
            } else {
                m.insert(k.clone(), v.trim().to_string());
            }
        }
        m
    }
}

fn is_zero_f64(x: &f64) -> bool {
    *x == 0.0
}

pub fn rotate(p: Pt, rot: u8) -> Pt {
    let mut q = p;
    for _ in 0..(rot % 4) {
        q = (-q.1, q.0);
    }
    q
}

impl Component {
    pub fn footprint_name(&self) -> String {
        if self.footprint.is_empty() { self.kind.default_footprint() } else { self.footprint.clone() }
    }

    /// The part number as drawn: with the unit's letter for a part of several units ("U1A", "U1B"; Q6).
    pub fn shown_refdes(&self) -> String {
        match &self.custom {
            Some(s) if s.units() > 1 => format!("{}{}", self.refdes, CustomSymbol::unit_letter(s.unit)),
            _ => self.refdes.clone(),
        }
    }

    /// The unit this placement draws (0 = A), and how many the part has.
    pub fn unit(&self) -> (u8, u8) {
        self.custom.as_ref().map_or((0, 1), |s| (s.unit, s.units()))
    }

    /// The name written for pin `pin` ("1", "2" ...) of a pin header, if there is one.
    pub fn pin_name(&self, pin: &str) -> Option<&str> {
        let k: usize = pin.parse::<usize>().ok()?.checked_sub(1)?;
        self.pin_names.get(k).map(|s| s.as_str()).filter(|s| !s.is_empty())
    }

    /// Pins as (name, absolute grid position).
    pub fn pins(&self) -> Vec<(String, Pt)> {
        if let Some(sym) = &self.custom {
            return sym.layout().pins.into_iter().map(|p| (p.number, (self.pos.0 + rotate(p.tip, self.rot).0, self.pos.1 + rotate(p.tip, self.rot).1))).collect();
        }
        if let Kind::Header(n) = self.kind
            && self.two_columns
        {
            return header2_pins(n)
                .into_iter()
                .map(|(num, off)| {
                    let r = rotate(off, self.rot);
                    (num, (self.pos.0 + r.0, self.pos.1 + r.1))
                })
                .collect();
        }
        self.kind
            .pins()
            .into_iter()
            .map(|(n, off)| {
                let r = rotate(off, self.rot);
                (n, (self.pos.0 + r.0, self.pos.1 + r.1))
            })
            .collect()
    }
}

impl Component {
    /// A pin header's rows (1 or 2) and whether it is a socket (female), read from its footprint's name (`header_footprint`).
    pub fn header_form(&self) -> (u8, bool) {
        header_form(&self.footprint)
    }
}

/// The rows (1 or 2) and the socket of a pin header's footprint name: `PinHeader_1x8`, `PinHeader_2x5`, `PinSocket_1x8`,
/// `PinSocket_2x5` (one row when the name says neither).
pub fn header_form(footprint: &str) -> (u8, bool) {
    let rows = if footprint.contains("_2x") { 2 } else { 1 };
    (rows, footprint.starts_with("PinSocket"))
}

/// The footprint of a pin header of `pins` pins in `rows` rows (2: `pins` even), a socket or not: the names the board reads.
pub fn header_footprint(pins: u8, rows: u8, socket: bool) -> String {
    let rows = rows.clamp(1, 2);
    format!("{}_{rows}x{}", if socket { "PinSocket" } else { "PinHeader" }, pins.div_ceil(rows))
}

/// The pins of a two-row header in the sheet's grid: the odd ones on the left (pointing left), the even ones on the right, row by
/// row from the top (1 2 / 3 4 / ...: the numbering of the board's 2-row headers).
pub fn header2_pins(n: u8) -> Vec<(String, Pt)> {
    (0..n as i32).map(|i| ((i + 1).to_string(), (if i % 2 == 0 { -2 } else { 2 }, 2 * (i / 2)))).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub a: Pt,
    pub b: Pt,
}

/// Net label: names the net it sits on; equal names are the same net.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub pos: Pt,
    pub text: String,
}

/// Sheet layout version. 0 = files saved before two-lead glyph parts (electrolytic, chip R/C/L)
/// got short leads; they are fixed up when read (see `RawSchematic`).
pub const LAYOUT_VERSION: u32 = 1;

/// The title block of a printed sheet: what the circuit is, which version, when, by whom.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TitleBlock {
    pub title: String,
    pub revision: String,
    pub date: String,
    pub author: String,
    pub note: String,
}

impl TitleBlock {
    pub fn is_empty(&self) -> bool {
        *self == TitleBlock::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "RawSchematic")]
pub struct Schematic {
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    pub labels: Vec<Label>,
    /// Bus lines: drawn thick, they connect nothing by themselves (see `bus.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buses: Vec<Wire>,
    /// Ports of this sheet, used when it is a child sheet of a sheet symbol (see `hierarchy.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<SheetPort>,
    pub layout_version: u32,
    /// Work-in-progress areas (min corner, max corner): ERC findings located inside are left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub erc_skip: Vec<(Pt, Pt)>,
    /// Current (A) a labelled net carries: the board import takes it as the net's current (track width, voltage drop).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub net_currents: BTreeMap<String, f64>,
    /// Differential pairs, as the two labelled nets (the "+" and the "-" line): the board import makes them a pair.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diff_pairs: Vec<(String, String)>,
    /// What the design asks for, as one table for all the sheets (net roles, parts that belong together, distances to keep).
    #[serde(default, skip_serializing_if = "DesignSpec::is_empty")]
    pub requirements: DesignSpec,
    /// Pins left unconnected on purpose, as (part reference designator, pin number): ERC does not ask about them (and asks when one of them is wired).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_connects: Vec<(String, String)>,
    /// Heat resistance (K/W) tying two parts (reference designators) through the board's copper, for the temperature-over-time run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thermal_links: Vec<(String, String, f64)>,
    /// Several sheets: every sheet, the one being edited (`active_sheet`) as an empty place (it is in the fields above). Empty = one sheet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheets: Vec<Sheet>,
    /// Title, revision, date and author, drawn at the corner of the exported sheet.
    #[serde(default, skip_serializing_if = "TitleBlock::is_empty")]
    pub title_block: TitleBlock,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub active_sheet: usize,
    /// What the ADCs measure, one way per row (`adc_measure.rs`): the table of readings, noise and stable digits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adc_measures: Vec<adc_measure::AdcMeasure>,
    /// The pin file written last and the firmware file checked last (`pindefs.rs`): the ERC says when they no longer match.
    #[serde(default, skip_serializing_if = "pindefs::FirmwareLink::is_empty")]
    pub firmware_link: pindefs::FirmwareLink,
    /// Review notes (付箋) of every sheet, each with its sheet (`design_spec::Note`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<design_spec::Note>,
    /// How the board's firmware is built and loaded (`firmware.rs`, W4).
    #[serde(default, skip_serializing_if = "firmware::FirmwareBuild::is_empty")]
    pub firmware: firmware::FirmwareBuild,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Default for Schematic {
    fn default() -> Self {
        Schematic { components: vec![], wires: vec![], labels: vec![], buses: vec![], ports: vec![], layout_version: LAYOUT_VERSION, erc_skip: vec![], net_currents: BTreeMap::new(), diff_pairs: vec![], requirements: DesignSpec::default(), no_connects: vec![], thermal_links: vec![], sheets: vec![], title_block: TitleBlock::default(), active_sheet: 0, adc_measures: vec![], firmware_link: Default::default(), notes: vec![], firmware: Default::default() }
    }
}

#[derive(Deserialize)]
struct RawSchematic {
    components: Vec<Component>,
    wires: Vec<Wire>,
    labels: Vec<Label>,
    #[serde(default)]
    buses: Vec<Wire>,
    #[serde(default)]
    ports: Vec<SheetPort>,
    #[serde(default)]
    layout_version: u32,
    #[serde(default)]
    erc_skip: Vec<(Pt, Pt)>,
    #[serde(default)]
    net_currents: BTreeMap<String, f64>,
    #[serde(default)]
    diff_pairs: Vec<(String, String)>,
    #[serde(default)]
    requirements: DesignSpec,
    #[serde(default)]
    no_connects: Vec<(String, String)>,
    #[serde(default)]
    thermal_links: Vec<(String, String, f64)>,
    #[serde(default)]
    sheets: Vec<Sheet>,
    #[serde(default)]
    title_block: TitleBlock,
    #[serde(default)]
    active_sheet: usize,
    #[serde(default)]
    adc_measures: Vec<adc_measure::AdcMeasure>,
    #[serde(default)]
    firmware_link: pindefs::FirmwareLink,
    #[serde(default)]
    notes: Vec<design_spec::Note>,
    #[serde(default)]
    firmware: firmware::FirmwareBuild,
}

impl From<RawSchematic> for Schematic {
    fn from(r: RawSchematic) -> Self {
        let mut s = Schematic { components: r.components, wires: r.wires, labels: r.labels, buses: r.buses, ports: r.ports, layout_version: r.layout_version, erc_skip: r.erc_skip, net_currents: r.net_currents, diff_pairs: r.diff_pairs, requirements: r.requirements, no_connects: r.no_connects, thermal_links: r.thermal_links, sheets: r.sheets, title_block: r.title_block, active_sheet: r.active_sheet, adc_measures: r.adc_measures, firmware_link: r.firmware_link, notes: r.notes, firmware: r.firmware };
        s.migrate();
        s
    }
}

impl Schematic {
    /// Ties two parts by `theta` K/W (replacing an earlier link between the same two, in either order); `theta` of 0 or less removes it.
    pub fn set_thermal_link(&mut self, a: &str, b: &str, theta: f64) {
        let same = |x: &(String, String, f64)| (x.0.eq_ignore_ascii_case(a) && x.1.eq_ignore_ascii_case(b)) || (x.0.eq_ignore_ascii_case(b) && x.1.eq_ignore_ascii_case(a));
        self.thermal_links.retain(|x| !same(x));
        if theta > 0.0 && theta.is_finite() {
            self.thermal_links.push((a.to_string(), b.to_string(), theta));
        }
    }

    /// Bring an old sheet up to date. Version 0 drew two-lead glyph parts with leads 4 grid steps
    /// long; now they are 2, like the basic symbols. Wire ends and labels on the old pin move to the
    /// new one; a wire that would turn diagonal gets a short stub to the old spot instead.
    fn migrate(&mut self) {
        if self.layout_version >= LAYOUT_VERSION {
            return;
        }
        self.layout_version = LAYOUT_VERSION;
        let mut stubs: Vec<Wire> = vec![];
        for c in &self.components {
            let Some(sym) = c.custom.as_ref().filter(|s| s.is_two_lead_glyph()) else { continue };
            for p in &sym.pins {
                let sign = if p.side == PinSide::Left { -1 } else { 1 };
                let at = |x: i32| {
                    let r = rotate((x, 0), c.rot);
                    (c.pos.0 + r.0, c.pos.1 + r.1)
                };
                let (old, new) = (at(4 * sign), at(2 * sign));
                for w in &mut self.wires {
                    for (end, other) in [(0, w.b), (1, w.a)] {
                        let e = if end == 0 { &mut w.a } else { &mut w.b };
                        if *e != old {
                            continue;
                        }
                        if new.0 == other.0 || new.1 == other.1 {
                            *e = new;
                        } else if !stubs.iter().any(|s| s.a == new && s.b == old) {
                            stubs.push(Wire { a: new, b: old });
                        }
                    }
                }
                for l in &mut self.labels {
                    if l.pos == old {
                        l.pos = new;
                    }
                }
            }
        }
        self.wires.retain(|w| w.a != w.b);
        self.wires.extend(stubs);
    }
}

/// A piece of a sheet that was copied: parts, wires and labels (what the clipboard of the editor holds).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fragment {
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    pub labels: Vec<Label>,
}

impl Fragment {
    pub fn is_empty(&self) -> bool {
        self.components.is_empty() && self.wires.is_empty() && self.labels.is_empty()
    }

    /// Every point that can join a net: the pins of the parts, the ends of the wires and the labels, moved by (`dx`, `dy`).
    pub fn contact_points(&self, dx: i32, dy: i32) -> Vec<Pt> {
        let mut v: Vec<Pt> = self.components.iter().flat_map(|c| c.pins().into_iter().map(|p| p.1)).collect();
        v.extend(self.wires.iter().flat_map(|w| [w.a, w.b]));
        v.extend(self.labels.iter().map(|l| l.pos));
        v.into_iter().map(|p| (p.0 + dx, p.1 + dy)).collect()
    }
}

/// Where the things of a pasted fragment ended up on the sheet (indices).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pasted {
    pub components: Vec<usize>,
    pub wires: Vec<usize>,
    pub labels: Vec<usize>,
}

impl Schematic {
    /// Add a component with the next free reference designator.
    fn next_refdes(&self, prefix: &str) -> String {
        let used = self
            .components
            .iter()
            .chain(self.sheets.iter().flat_map(|s| s.components.iter()))
            .filter(|c| !c.kind.is_power_symbol())
            .filter_map(|c| c.refdes.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok()))
            .max()
            .unwrap_or(0);
        format!("{prefix}{}", used + 1)
    }

    /// A copy of the given parts, wires and labels (indices), for the clipboard.
    pub fn copy_fragment(&self, comps: &[usize], wires: &[usize], labels: &[usize]) -> Fragment {
        let pick = |n: usize, list: &[usize]| -> Vec<usize> {
            let mut v: Vec<usize> = list.iter().copied().filter(|&i| i < n).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        Fragment {
            components: pick(self.components.len(), comps).into_iter().map(|i| self.components[i].clone()).collect(),
            wires: pick(self.wires.len(), wires).into_iter().map(|i| self.wires[i].clone()).collect(),
            labels: pick(self.labels.len(), labels).into_iter().map(|i| self.labels[i].clone()).collect(),
        }
    }

    /// Put a copy of `f` on the sheet, moved by (`dx`, `dy`) grid steps. Parts get the next free reference designators
    /// (a copy of R1 is R3 when R2 exists); wires and labels keep their shape. Returns where the new things are.
    pub fn paste_fragment(&mut self, f: &Fragment, dx: i32, dy: i32) -> Pasted {
        let mut out = Pasted::default();
        for c in &f.components {
            let mut c = c.clone();
            c.pos = (c.pos.0 + dx, c.pos.1 + dy);
            c.refdes = if c.kind.is_power_symbol() {
                format!("#PWR{:02}", self.components.iter().filter(|x| x.kind.is_power_symbol()).count() + 1)
            } else {
                let prefix = c.custom.as_ref().map_or_else(|| c.kind.prefix().to_string(), |s| s.prefix.clone());
                self.next_refdes(&prefix)
            };
            self.components.push(c);
            out.components.push(self.components.len() - 1);
        }
        for w in &f.wires {
            self.wires.push(Wire { a: (w.a.0 + dx, w.a.1 + dy), b: (w.b.0 + dx, w.b.1 + dy) });
            out.wires.push(self.wires.len() - 1);
        }
        for l in &f.labels {
            self.labels.push(Label { pos: (l.pos.0 + dx, l.pos.1 + dy), text: l.text.clone() });
            out.labels.push(self.labels.len() - 1);
        }
        out
    }

    pub fn add(&mut self, kind: Kind, pos: Pt, rot: u8) -> usize {
        let refdes = if kind.is_power_symbol() {
            format!("#PWR{:02}", self.components.iter().filter(|c| c.kind.is_power_symbol()).count() + 1)
        } else {
            self.next_refdes(kind.prefix())
        };
        self.components.push(Component {
            refdes,
            kind,
            value: kind.default_value().to_string(),
            pos,
            rot: rot % 4,
            footprint: kind.default_footprint(),
            custom: None,
            // a current source is a test source: there is no such part to put on the board
            sim_only: kind == Kind::ISource,
            pin_names: vec![],
            theta: 0.0,
            tc_ppm: 0.0,
            cth: 0.0,
            t_max: 0.0,
            zth: vec![],
            theta_jc: 0.0,
            heatsink: 0.0,
            sub: None,
            shops: Default::default(), maker: String::new(), mpn: String::new(), fields: Default::default(), dnp: false,
            mount: None,
            adapter: None,
            two_columns: false,
            contact: None,
        });
        self.components.len() - 1
    }

    /// The basic parts still on their surface-mount default footprint (R_0805 ...) that have a through-hole one (`Kind::lead_footprint`):
    /// the breadboard plugs in leaded parts, and a board made from the same schematic gets 0805 chips unless they are changed.
    pub fn surface_mount_defaults(&self) -> Vec<String> {
        self.components
            .iter()
            .filter(|c| !c.sim_only && c.kind.lead_footprint().is_some() && c.footprint_name() == c.kind.default_footprint())
            .map(|c| c.refdes.clone())
            .collect()
    }

    /// Gives those parts (`surface_mount_defaults`) their through-hole footprint; returns their designators. A footprint chosen by
    /// hand (anything but the default) is left alone.
    pub fn to_lead_parts(&mut self) -> Vec<String> {
        let names = self.surface_mount_defaults();
        for c in self.components.iter_mut().filter(|c| names.contains(&c.refdes)) {
            if let Some(f) = c.kind.lead_footprint() {
                c.footprint = f.to_string();
            }
        }
        names
    }

    /// Place a library part. `footprint` is the footprint name the part uses on the PCB.
    /// Whether component `i` is a further unit of a part placed earlier (the same part number, Q6): it adds its pins to the
    /// part's nets, but the part itself (its footprint, its line in the parts list, a model of the whole part) is the first's.
    pub fn repeat_unit(&self, i: usize) -> bool {
        let c = &self.components[i];
        c.custom.as_ref().is_some_and(|s| s.units() > 1) && self.components[..i].iter().any(|o| o.refdes == c.refdes && o.custom.is_some())
    }

    /// After the part of placement `i` changed (its number, value, footprint, model): the same in its other units, which were
    /// `old_refdes` and drew the same part (Q6). Each keeps its own unit and place.
    pub fn sync_units(&mut self, i: usize, old_refdes: &str) {
        let Some(src) = self.components.get(i).cloned() else { return };
        let Some(sym) = src.custom.as_ref().filter(|s| s.units() > 1) else { return };
        for (j, c) in self.components.iter_mut().enumerate() {
            if j == i || c.refdes != old_refdes || c.custom.as_ref().is_none_or(|x| x.name != sym.name) {
                continue;
            }
            let unit = c.unit().0;
            c.refdes = src.refdes.clone();
            c.value = src.value.clone();
            c.footprint = src.footprint.clone();
            (c.maker, c.mpn, c.dnp, c.fields) = (src.maker.clone(), src.mpn.clone(), src.dnp, src.fields.clone());
            let mut s = sym.clone();
            s.unit = unit;
            c.custom = Some(s);
        }
    }

    /// The next unit of the part of placement `i` that is not placed yet, placed beside it (to the right, 12 grid steps on):
    /// its index, or None when every unit is placed (Q6).
    pub fn place_next_unit(&mut self, i: usize) -> Option<usize> {
        let c = self.components.get(i)?;
        let sym = c.custom.as_ref().filter(|s| s.units() > 1)?;
        let placed = self.placed_units(i);
        let next = (0..sym.units()).find(|u| !placed.contains(u))?;
        self.place_unit(i, next)
    }

    /// The units of the part of placement `i` (same number, same part) that are on the sheet.
    pub fn placed_units(&self, i: usize) -> Vec<u8> {
        let Some(c) = self.components.get(i) else { return vec![] };
        let name = c.custom.as_ref().map(|x| x.name.as_str());
        self.components.iter().filter(|o| o.refdes == c.refdes && o.custom.as_ref().map(|x| x.name.as_str()) == name).map(|o| o.unit().0).collect()
    }

    /// Place the unit `unit` of the part of placement `i` (Q6), to its right; None when it is on the sheet already or the part
    /// has no such unit. A script that wires a pin of a gate not yet placed (`net X U1.4`) places that gate this way.
    pub fn place_unit(&mut self, i: usize, unit: u8) -> Option<usize> {
        let c = self.components.get(i)?.clone();
        let sym = c.custom.as_ref().filter(|s| s.units() > 1)?;
        if unit >= sym.units() || self.placed_units(i).contains(&unit) {
            return None;
        }
        let next = unit;
        let mut n = c.clone();
        if let Some(s) = n.custom.as_mut() {
            s.unit = next;
        }
        // to the right, past whatever is already there
        let mut x = c.pos.0 + 12;
        while self.components.iter().any(|o| (o.pos.0 - x).abs() < 6 && (o.pos.1 - c.pos.1).abs() < 6) {
            x += 12;
        }
        n.pos = (x, c.pos.1);
        self.components.push(n);
        Some(self.components.len() - 1)
    }

    /// The parts, each once: a part of several units by its first placement (Q6).
    pub fn placed_parts(&self) -> impl Iterator<Item = &Component> {
        self.components.iter().enumerate().filter(|(i, _)| !self.repeat_unit(*i)).map(|(_, c)| c)
    }

    pub fn add_custom(&mut self, sym: CustomSymbol, value: &str, footprint: &str, pos: Pt, rot: u8) -> usize {
        let refdes = self.next_refdes(&sym.prefix);
        self.components.push(Component {
            refdes,
            kind: Kind::Custom,
            value: value.to_string(),
            pos,
            rot: rot % 4,
            footprint: footprint.to_string(),
            custom: Some(sym),
            sim_only: false,
            pin_names: vec![],
            theta: 0.0,
            tc_ppm: 0.0,
            cth: 0.0,
            t_max: 0.0,
            zth: vec![],
            theta_jc: 0.0,
            heatsink: 0.0,
            sub: None,
            shops: Default::default(), maker: String::new(), mpn: String::new(), fields: Default::default(), dnp: false,
            mount: None,
            adapter: None,
            two_columns: false,
            contact: None,
        });
        self.components.len() - 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinSide {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymPin {
    /// Pin number as printed in the datasheet; also the pad name in the footprint and the
    /// pin id used in netlists.
    pub number: String,
    pub name: String,
    pub side: PinSide,
    /// A pin that only exists for the simulation (e.g. the light or magnetic-field input of a
    /// sensor model): it has no pad and is left out of the board netlist.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sim_only: bool,
    /// Empty pin places left before this pin on its side of the box (to group pins: the supply apart from the
    /// signals, as data sheets draw them). 0 = none.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub gap: u8,
    /// What the pin does electrically, for the ERC (`PinKind`); None = not said (the checks by name only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<PinKind>,
    /// The unit the pin is drawn on (Q6): 0 = A, 1 = B ... A part whose pins are all on A is one symbol, as before; a dual
    /// op amp has its second channel on B (and the supply pins on A, as many libraries draw it).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub unit: u8,
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimKind {
    /// `.model` card; instantiated as `<element><ref> nodes... <name>`.
    Model,
    /// `.subckt` ... `.ends`; instantiated as `X<ref> nodes... <name>`.
    Subckt,
}

/// Electrical behaviour of a part for simulation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimModel {
    pub kind: SimKind,
    /// SPICE element letter for `Model` (D, Q, M, J, ...). Ignored for subcircuits.
    #[serde(default)]
    pub element: String,
    /// Model or subcircuit name used on the instance line.
    pub name: String,
    /// Full `.model` card or `.subckt` block.
    pub text: String,
    /// Symbol pin numbers in the node order the model expects.
    pub pins: Vec<String>,
    /// A model of one unit (one channel of a dual op amp, Q6): per unit, its pin numbers in the model's node order (`pins` is
    /// unit A's); each placed unit is an instance of the model. Empty: the model is the whole part, one instance per part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<Vec<String>>,
    /// Characteristics for built-in simulators (gain, Vf, ... ); free form.
    #[serde(default)]
    pub params: BTreeMap<String, f64>,
    /// What the model leaves out or only approximates, one sentence each. Shown next to the part
    /// so that a result is not mistaken for the real part's behaviour.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<String>,
    /// Where the model comes from (docs/model-policy.md, sections 1 and 4). None = not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ModelOrigin>,
}

/// The kind of a part model (docs/model-policy.md, section 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginKind {
    /// Made by circuitCad from public figures (the data sheet, own measurements).
    Equivalent,
    /// The maker's own `.model` / `.subckt`, read from a file the user has.
    Vendor,
    /// An ideal part, or values with parasitics (chip parts, generic diodes ...).
    Generic,
}

/// Where a model comes from: its kind and the document it was made from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelOrigin {
    pub kind: OriginKind,
    /// The data sheet (maker, document number, revision) or the vendor file the model was made from or read from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

impl ModelOrigin {
    pub fn new(kind: OriginKind, source: impl Into<String>) -> Self {
        ModelOrigin { kind, source: source.into() }
    }
}

/// One datasheet row: a rated or typical figure, e.g. ("順方向電圧", "0.9V", "IF = 1A").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpecRow {
    pub name: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub condition: String,
}

/// Datasheet information of a part: the absolute maximum ratings (beyond them the part can be
/// damaged) and any other figures worth keeping next to it. All of it is optional.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartRatings {
    /// Largest voltage the part may see (reverse voltage, Vce, Vds, supply), in volts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_max: Option<f64>,
    /// Largest continuous current, in amperes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i_max: Option<f64>,
    /// Largest power the part may dissipate, in watts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p_max: Option<f64>,
    /// Highest temperature (°C) of the junction or the element, from the data sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_max: Option<f64>,
    /// The surrounding temperature (°C) above which the rated power `p_max` must be lowered (to zero at `t_max`): the data sheet's
    /// derating curve (70 °C for most chip resistors, 25 °C for most transistors).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derate_from: Option<f64>,
    /// The data sheet's transient thermal impedance (Zth, junction to case) as Foster stages `[R K/W, τ s]`: the temperature a power
    /// step brings is `P · Σ R (1 − e^(−t/τ))`. Fitted to points read off the curve (`sim_core::fit_foster`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zth: Vec<[f64; 2]>,
    /// Heat resistance from the junction to the case (θjc, K/W), from the data sheet: the copper and a heat sink act only beyond it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theta_jc: Option<f64>,
    /// Heat resistance from the junction to the air (θJA, K/W) with the part on its smallest pads (or a leaded part in free air), from
    /// the data sheet: the self-heating run's θ of a placed part whose own θ is not given (the board copper is added to it). A θJA
    /// measured on a large board (JEDEC 2s2p, 1 in² of copper) is not this one: the copper is counted from the board instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theta_ja: Option<f64>,
    /// A crystal's load capacitance (CL, pF) from its data sheet: the design review checks the two capacitors beside it against it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_pf: Option<f64>,
    /// Rated / typical figures from the data sheet, free form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<SpecRow>,
    /// The ripple current an electrolytic capacitor may carry (from the data sheet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ripple: Option<RippleRating>,
    /// The endurance of an electrolytic capacitor: hours at its highest temperature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<LifeRating>,
    /// A power inductor's rated currents: the heating (rms) and the saturation (peak) one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coil: Option<CoilRating>,
    /// A polar capacitor's voltage limits below its rated voltage (a solid tantalum's derating and reverse voltage).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polar: Option<PolarRating>,
    /// A transistor's safe operating area: the data sheet's graph of the current it stands at each voltage, by pulse length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soa: Option<soa::SoaRating>,
}

/// A polar capacitor's voltage limits as shares of its rated voltage `v_max`: `work` the highest voltage the maker
/// recommends to work at (solid tantalum: 0.5, the surge and the leakage's runaway), `reverse` the reverse voltage it
/// takes for a short time (0.15 at 25 °C).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PolarRating {
    pub work: f64,
    pub reverse: f64,
}

/// A power inductor's rated currents from its data sheet: `i_rms` the rms current that warms it by the data sheet's
/// rise (40 °C on most), `i_sat` the current at which its inductance has fallen by `sat_drop` (0.3 = 30 %).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CoilRating {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i_rms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i_sat: Option<f64>,
    #[serde(default)]
    pub sat_drop: f64,
}

/// Rated ripple current: `i_rms` amperes (rms) at `freq_hz`, at the capacitor's highest temperature.
/// `coeffs` is the data sheet's table of multipliers by frequency (low frequencies carry less).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RippleRating {
    pub i_rms: f64,
    /// The frequency the rated current is given at (100 kHz on most data sheets).
    pub freq_hz: f64,
    /// (frequency in Hz, multiplier), from the data sheet's "multiplier for ripple current" table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coeffs: Vec<(f64, f64)>,
}

impl RippleRating {
    /// The ripple current allowed at `freq` Hz: the rated current times the table's multiplier at that
    /// frequency relative to the one at the rated frequency (the table is interpolated on a log frequency axis,
    /// and held at its ends). Without a table, the rated current at every frequency.
    pub fn allowed_at(&self, freq: f64) -> f64 {
        let at = |f: f64| -> f64 {
            let pts = &self.coeffs;
            let (first, last) = match (pts.first(), pts.last()) {
                (Some(a), Some(b)) => (a, b),
                _ => return 1.0,
            };
            if f <= first.0 {
                return first.1;
            }
            if f >= last.0 {
                return last.1;
            }
            let k = pts.windows(2).position(|w| f >= w[0].0 && f <= w[1].0).unwrap_or(0);
            let (a, b) = (pts[k], pts[k + 1]);
            let x = (f.ln() - a.0.ln()) / (b.0.ln() - a.0.ln());
            a.1 + (b.1 - a.1) * x
        };
        let reference = at(self.freq_hz.max(1.0));
        if reference <= 0.0 { self.i_rms } else { self.i_rms * at(freq.max(1.0)) / reference }
    }
}

/// Endurance: the capacitor lasts `hours` at `temp_c` (its highest temperature), rated voltage and ripple current.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LifeRating {
    pub hours: f64,
    pub temp_c: f64,
}

impl LifeRating {
    /// The usual rule: every 10 degrees below the rated temperature doubles the life, every 10 above halves it.
    pub fn at(&self, core_temp_c: f64) -> f64 {
        self.hours * 2f64.powf((self.temp_c - core_temp_c) / 10.0)
    }
}

impl PartRatings {
    pub fn is_empty(&self) -> bool {
        self.v_max.is_none() && self.i_max.is_none() && self.p_max.is_none() && self.t_max.is_none() && self.derate_from.is_none() && self.zth.is_empty() && self.theta_jc.is_none() && self.theta_ja.is_none() && self.load_pf.is_none() && self.rows.is_empty() && self.ripple.is_none() && self.life.is_none() && self.coil.is_none() && self.polar.is_none() && self.soa.is_none()
    }

    /// "最大定格: 電圧 40V・電流 1A・電力 1W" plus the free rows, for tooltips.
    pub fn summary(&self) -> String {
        let fmt = |v: f64, u: &str| format!("{}{u}", trim_float(v));
        let mut max = vec![];
        if let Some(v) = self.v_max {
            max.push(format!("電圧 {}", fmt(v, "V")));
        }
        if let Some(i) = self.i_max {
            max.push(format!("電流 {}", fmt(i, "A")));
        }
        if let Some(p) = self.p_max {
            max.push(format!("電力 {}", fmt(p, "W")));
        }
        if let Some(t) = self.t_max {
            max.push(format!("温度 {}", fmt(t, "℃")));
        }
        let mut t = String::new();
        if !max.is_empty() {
            t.push_str(&format!("最大定格: {}", max.join("・")));
        }
        if let Some(r) = &self.ripple {
            if !t.is_empty() {
                t.push('\n');
            }
            t.push_str(&format!("定格リップル電流: {}A rms ({}Hz)", trim_float(r.i_rms), trim_float(r.freq_hz)));
        }
        if let Some(l) = &self.life {
            if !t.is_empty() {
                t.push('\n');
            }
            t.push_str(&format!("寿命: {} 時間 ({}℃)", trim_float(l.hours), trim_float(l.temp_c)));
        }
        if let Some(cl) = self.load_pf {
            if !t.is_empty() {
                t.push('\n');
            }
            t.push_str(&format!("負荷容量 CL: {}pF", trim_float(cl)));
        }
        for r in &self.rows {
            if !t.is_empty() {
                t.push('\n');
            }
            t.push_str(&format!("{}: {}", r.name, r.value));
            if !r.condition.is_empty() {
                t.push_str(&format!(" ({})", r.condition));
            }
        }
        t
    }
}

fn trim_float(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomSymbol {
    pub name: String,
    pub prefix: String,
    pub pins: Vec<SymPin>,
    #[serde(default)]
    pub sim: Option<SimModel>,
    /// Data sheet ratings of the part (None = not given).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratings: Option<PartRatings>,
    /// "capacitor" / "resistor" / "inductor": drawn as that symbol instead of a box (two pins, left and right).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub glyph: String,
    /// Where to buy it: shop id ("akizuki", "digikey", "lcsc") -> the shop's own part number.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub shops: std::collections::BTreeMap<String, String>,
    /// How the part is programmed (ISP, UART bootloader, SWD ...): the pins each way needs. The ERC warns when no way has all
    /// its pins on a connector. Empty = not a programmable part (or not known).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programming: Vec<ProgInterface>,
    /// The parts the data sheet says to put beside it (a regulator's input and output capacitors): placed with it on request.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companions: Vec<Companion>,
    /// Which unit this placement draws (Q6): 0 = A. The pins keep every unit's (`SymPin::unit`); the layout shows this one's.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub unit: u8,
    /// The part's own drawing (`symbol_art`): drawn instead of its standard glyph, with or without the box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<symbol_art::SymArt>,
}

/// A part the data sheet recommends beside this one: `kind` ("C", "R", "L") of `value` between the pin `pin` (its number) and
/// `to`: "GND" (a ground symbol) or another pin's number. `name` is the data sheet's ("CIN"), `note` its conditions and page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Companion {
    pub name: String,
    pub kind: String,
    pub value: String,
    pub pin: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// One way to write the program into a chip: a name for people ("ISP (SPI)") and the pin names it needs.
/// A name that several pins share (GND, VCC) is satisfied by any one of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgInterface {
    pub name: String,
    pub pins: Vec<String>,
}

pub struct PinGeom {
    pub number: String,
    pub name: String,
    pub side: PinSide,
    /// Connection point (relative to the component origin, before rotation).
    pub tip: Pt,
    /// Where the lead meets the body.
    pub edge: Pt,
}

pub struct SymLayout {
    /// Body half-extents.
    pub hw: i32,
    pub hh: i32,
    pub pins: Vec<PinGeom>,
}

impl CustomSymbol {
    /// How many units the part has (1 for a part drawn as one symbol).
    pub fn units(&self) -> u8 {
        self.pins.iter().map(|p| p.unit).max().map_or(1, |u| u + 1)
    }

    /// The letter of unit `u` (0 = A).
    pub fn unit_letter(u: u8) -> char {
        (b'A' + u.min(25)) as char
    }

    /// This placement's unit as a symbol of its own: only its pins (the layout, the glyph and the box size follow them).
    pub fn unit_view(&self) -> std::borrow::Cow<'_, CustomSymbol> {
        if self.units() <= 1 {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut s = self.clone();
        s.pins.retain(|p| p.unit == self.unit);
        for p in &mut s.pins {
            p.unit = 0;
        }
        s.unit = 0;
        std::borrow::Cow::Owned(s)
    }

    /// The model's pin numbers for this placement: its unit's, for a model of one unit; else the whole part's.
    pub fn sim_pins(&self) -> Option<&[String]> {
        let m = self.sim.as_ref()?;
        Some(match m.units.get(self.unit as usize) {
            Some(u) if !m.units.is_empty() => u,
            _ => &m.pins,
        })
    }

    /// A capacitor / resistor / inductor glyph with one lead on each of the left and right.
    pub fn is_two_lead_glyph(&self) -> bool {
        !self.has_art()
            && matches!(self.glyph.as_str(), "capacitor" | "electrolytic" | "resistor" | "inductor")
            && self.pins.len() == 2
            && self.pins.iter().all(|p| matches!(p.side, PinSide::Left | PinSide::Right))
    }

    /// The part has its own drawing (`art`): no standard glyph, the box layout.
    pub fn has_art(&self) -> bool {
        self.art.as_ref().is_some_and(|a| !a.is_empty())
    }

    /// The standard-symbol glyph a bundled part gets, guessed from its name and pin names ("" = none).
    pub fn inferred_glyph(&self) -> &'static str {
        let by_name: &[(&[&str], &str)] = &[
            (&["1N4001", "1N4007", "1N4148", "1N5408", "UF4007"], "diode"),
            (&["1N4728A", "1N4733A", "1N4742A"], "zener"),
            (&["1N5817", "1N5819", "1N5822", "SS14", "BAT54"], "schottky"),
            (&["2N3904", "BC547", "BD139", "PN2222A", "S8050", "TIP120"], "npn"),
            (&["2N3906", "BD140", "S8550", "TIP125"], "pnp"),
            (&["2N7000", "BSS138", "AO3400A", "IRF540N", "IRFZ44N", "IRLZ44N"], "nmos"),
            (&["AO3401A", "IRF9540N"], "pmos"),
            (&["LM324", "LM358", "MCP6001", "MCP6002", "NE5532", "TL072"], "opamp"),
            (&["LM393", "LM339", "LM311", "LM2903"], "comparator"),
            (&["LDR_GL5528"], "ldr"),
            (&["BPW34"], "photodiode"),
            (&["TL431"], "shunt_reg"),
        ];
        if let Some((_, g)) = by_name.iter().find(|(names, _)| names.contains(&self.name.as_str())) {
            return g;
        }
        if self.name.starts_with("XTAL") {
            return "crystal";
        }
        // the 74HC gates (also "74HC32D" / "74HC00N"): one mark of the gate in the middle of the box
        let base = self.name.trim_end_matches(['D', 'N']);
        for (num, g) in [("00", "gate_nand"), ("02", "gate_nor"), ("04", "gate_not"), ("08", "gate_and"), ("14", "gate_schmitt"), ("32", "gate_or"), ("86", "gate_xor")] {
            if base == format!("74HC{num}") || base == format!("74HCT{num}") || base == format!("74LS{num}") {
                return g;
            }
        }
        // flip-flops, counters and shift registers: a mark of their kind in the box
        for (nums, g) in [(&["74"][..], "ff_d"), (&["4017", "4020", "4040", "161", "163", "393"][..], "counter"), (&["595", "164"][..], "shift_reg")] {
            if nums.iter().any(|n| ["74HC", "74HCT", "74LS", "CD"].iter().any(|f| base == format!("{f}{n}"))) {
                return g;
            }
        }
        let has = |n: &str| self.pins.iter().any(|p| p.name == n);
        if self.pins.len() == 4 && has("P1") && has("P2") && has("S1") && has("S2") {
            return "transformer";
        }
        if self.pins.len() == 2 && has("+") && has("-") {
            return "battery";
        }
        // a three-terminal regulator: input, output and ground
        if self.pins.len() == 3 && has("GND") && (has("IN") || has("VIN")) && (has("OUT") || has("VOUT")) {
            return "regulator";
        }
        ""
    }

    /// Body half-extents of a standard symbol drawn small: diodes and batteries (two leads, left and
    /// right), crystals and transistors (left lead, top and bottom leads) take the room of a chip part.
    fn compact_size(&self) -> Option<(i32, i32)> {
        if self.has_art() {
            return None;
        }
        let on = |s: PinSide| self.pins.iter().filter(|p| p.side == s).count();
        match self.glyph.as_str() {
            "diode" | "zener" | "schottky" | "tvs" | "tvs_bi" | "battery" if self.pins.len() == 2 && on(PinSide::Left) == 1 && on(PinSide::Right) == 1 => Some((0, 1)),
            // a crystal: leads left and right like a capacitor, the case pins (or a ceramic resonator's middle lead) just below
            "crystal" if on(PinSide::Left) == 1 && on(PinSide::Right) == 1 && self.pins.len() == 2 + on(PinSide::Bottom) => Some((0, 1)),
            // a common-mode choke: two leads a side, the windings 4 wide between leads one grid step long
            "cmchoke" if self.pins.len() == 4 && on(PinSide::Left) == 2 && on(PinSide::Right) == 2 => Some((1, 1)),
            "npn" | "pnp" | "nmos" | "pmos" | "njf" | "pjf" if self.pins.len() == 3 && on(PinSide::Left) == 1 && on(PinSide::Top) == 1 && on(PinSide::Bottom) == 1 => Some((0, 0)),
            _ => None,
        }
    }

    /// Box symbol: pins on each side are spaced 2 grid steps apart, in the order given; a pin's `gap` leaves that many
    /// empty places before it.
    pub fn layout(&self) -> SymLayout {
        if self.units() > 1 {
            return self.unit_view().layout();
        }
        // places on a side: its pins and the empty places between them
        let tail = |s: PinSide| {
            let k = match s {
                PinSide::Left => 0,
                PinSide::Right => 1,
                PinSide::Top => 2,
                PinSide::Bottom => 3,
            };
            self.art.as_ref().filter(|_| self.pins.iter().any(|p| p.side == s)).map_or(0, |a| a.tail[k] as i32)
        };
        let count = |s: PinSide| self.pins.iter().filter(|p| p.side == s).map(|p| 1 + p.gap as i32).sum::<i32>() + tail(s);
        let (hw, hh) = if self.is_two_lead_glyph() {
            // drawn as the basic symbol: pin tips at +-2, same as the basic C/R/L
            (0, 1)
        } else if let Some(size) = self.compact_size() {
            size
        } else {
            let (mw, mh) = self.art.as_ref().map_or((0, 0), |a| (a.min_hw, a.min_hh));
            (2.max(mw).max(count(PinSide::Top).max(count(PinSide::Bottom))), 2.max(mh).max(count(PinSide::Left).max(count(PinSide::Right))))
        };
        let mut idx = [0i32; 4];
        let mut pins = vec![];
        for p in &self.pins {
            let (slot, n) = match p.side {
                PinSide::Left => (0, count(PinSide::Left)),
                PinSide::Right => (1, count(PinSide::Right)),
                PinSide::Top => (2, count(PinSide::Top)),
                PinSide::Bottom => (3, count(PinSide::Bottom)),
            };
            idx[slot] += p.gap as i32;
            let along = -(n - 1) + 2 * idx[slot];
            idx[slot] += 1;
            let (tip, edge) = match p.side {
                PinSide::Left => ((-(hw + 2), along), (-hw, along)),
                PinSide::Right => ((hw + 2, along), (hw, along)),
                PinSide::Top => ((along, -(hh + 2)), (along, -hh)),
                PinSide::Bottom => ((along, hh + 2), (along, hh)),
            };
            pins.push(PinGeom { number: p.number.clone(), name: p.name.clone(), side: p.side, tip, edge });
        }
        SymLayout { hw, hh, pins }
    }
}

/// Is `p` on segment `a`-`b` (inclusive of endpoints)? Exact for integer grids.
pub fn on_segment(p: Pt, a: Pt, b: Pt) -> bool {
    let cross = (b.0 - a.0) as i64 * (p.1 - a.1) as i64 - (b.1 - a.1) as i64 * (p.0 - a.0) as i64;
    cross == 0 && p.0 >= a.0.min(b.0) && p.0 <= a.0.max(b.0) && p.1 >= a.1.min(b.1) && p.1 <= a.1.max(b.1)
}

#[cfg(test)]
mod test_layouts;
#[cfg(test)]
mod tests;
