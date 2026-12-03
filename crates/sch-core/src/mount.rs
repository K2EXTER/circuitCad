//! How a part goes onto a breadboard, stripboard or perfboard built by hand (B5), from its footprint: a DIP chip into a turned-pin
//! IC socket, a surface-mount chip (SOP, QFN, QFP, SOT-23, a crystal) soldered on an adapter board whose pins go into turned-pin
//! socket strips like a DIP or a SIP, a surface-mount resistor or capacitor swapped for its leaded twin, the rest straight in.
//!
//! The adapter keeps the chip's pin numbers (pin 1 of the chip is pin 1 of the adapter, the DIP numbering around), so a pin's
//! place on the board follows its number, also when the symbol leaves some pins out (`Mount::slots`).

use crate::{Component, Kind};
use serde::{Deserialize, Serialize};

/// How the person chose to put a part on a board built by hand (`Component::mount`), over what its footprint says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountChoice {
    /// Straight in, no socket or adapter (a chip soldered in).
    Direct,
    /// A surface-mount two-lead part built with the leaded part of the same value instead.
    Leaded,
    /// A surface-mount two-lead chip with a lead (tinned wire) soldered to each end, its leads put through the holes as a leaded part's.
    Wired,
    /// A surface-mount chip on the copper side across two holes side by side (`Mount::Back`).
    Lands,
}

impl MountChoice {
    pub const ALL: [MountChoice; 4] = [MountChoice::Direct, MountChoice::Leaded, MountChoice::Wired, MountChoice::Lands];

    /// The word in a ccad script (`mount R11 wired`).
    pub fn key(self) -> &'static str {
        match self {
            MountChoice::Direct => "direct",
            MountChoice::Leaded => "leaded",
            MountChoice::Wired => "wired",
            MountChoice::Lands => "lands",
        }
    }

    pub fn from_key(k: &str) -> Option<MountChoice> {
        Self::ALL.into_iter().find(|m| m.key().eq_ignore_ascii_case(k))
    }

    /// The name on the screen.
    pub fn label(self) -> &'static str {
        match self {
            MountChoice::Direct => "そのまま差す",
            MountChoice::Leaded => "同じ値のリード部品に替える",
            MountChoice::Wired => "チップにリード線を付けて差す",
            MountChoice::Lands => "裏のランドに直接",
        }
    }

    /// Whether this choice can be made for this part: the last three are for a two-lead surface-mount part only.
    pub fn fits(self, c: &Component, leads: usize) -> bool {
        match self {
            MountChoice::Direct => true,
            MountChoice::Leaded | MountChoice::Wired => leads == 2 && matches!(mount_of(c, leads), Mount::Leaded | Mount::Adapter { pins: 2, .. }),
            MountChoice::Lands => leads == 2 && matches!(c.kind, Kind::Resistor | Kind::Capacitor) && matches!(mount_of(c, leads), Mount::Leaded),
        }
    }
}

/// An adapter board chosen by the person (`Component::adapter`, `mount D1 adapter=DIP6 width=2 pads=1,3,5`): its pins, its rows
/// apart in holes (0: one row) and the pad each chip pin sits on (`Mount::Adapter`'s `pads`; empty: pin n on pad n).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterSpec {
    pub pins: u16,
    pub width: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<u16>,
}

impl AdapterSpec {
    /// Why this adapter does not fit a part of `leads` pins (None: it fits): the pads within the adapter, one for each pin, none twice.
    pub fn problem(&self, leads: usize) -> Option<String> {
        if self.pins < 2 || (self.width > 0 && self.pins % 2 == 1) {
            return Some(format!("変換基板のピン数 {} が合いません (2 列なら偶数)", self.pins));
        }
        if (self.pins as usize) < leads {
            return Some(format!("変換基板のピン数 {} が部品のピン数 {leads} より少ない", self.pins));
        }
        if self.pads.is_empty() {
            return None;
        }
        if self.pads.len() != leads {
            return Some(format!("パッドの番号が {} 個です。部品のピン 1〜{leads} の順に {leads} 個書いてください", self.pads.len()));
        }
        if let Some(p) = self.pads.iter().find(|p| **p == 0 || **p > self.pins) {
            return Some(format!("パッド {p} は変換基板のパッド 1〜{} にありません", self.pins));
        }
        let mut seen = self.pads.clone();
        seen.sort_unstable();
        seen.dedup();
        (seen.len() != self.pads.len()).then(|| "同じパッドに 2 つのピンは載りません".to_string())
    }
}

/// How the part goes onto a board built by hand: the person's choice (`Component::adapter`, `Component::mount`) where it fits the
/// part, else from the footprint (`mount_of`).
pub fn mount_for(c: &Component, leads: usize) -> Mount {
    if let Some(a) = c.adapter.as_ref().filter(|a| a.problem(leads).is_none()) {
        let package = match mount_of(c, leads) {
            Mount::Adapter { package, .. } => package,
            _ => c.footprint.split('_').next().unwrap_or_default().to_string(),
        };
        return Mount::Adapter { package, pins: a.pins, width: a.width, pads: a.pads.clone() };
    }
    match c.mount.filter(|m| m.fits(c, leads)) {
        None => mount_of(c, leads),
        Some(MountChoice::Direct) => Mount::Direct,
        Some(MountChoice::Leaded) => Mount::Leaded,
        Some(MountChoice::Wired) => Mount::Wired,
        Some(MountChoice::Lands) => Mount::Back { size: back_size(c).unwrap_or("0805").to_string() },
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mount {
    /// Leads straight into the board (a header, a TO-92 or TO-220 part, a leaded resistor).
    #[default]
    Direct,
    /// A DIP chip in a turned-pin IC socket of `pins` pins, its rows `width` holes apart.
    Socket { pins: u16, width: u16 },
    /// A surface-mount two-lead part (a 0805 resistor, a SOD-123 diode) built with the leaded part of the same value instead.
    Leaded,
    /// A surface-mount two-lead chip with a lead (tinned wire) soldered to each end, put through two holes as a leaded part (the
    /// person's choice, `MountChoice::Wired`): on the parts list it stays the chip.
    Wired,
    /// A surface-mount part soldered on an adapter board of `pins` pins: two rows `width` holes apart like a DIP, or one row (a SIP)
    /// when `width` is 0. Its pins go into turned-pin socket strips. `pads`: the adapter's pad each chip pin sits on (the chip's
    /// pin n on `pads[n - 1]`, counted as a DIP's pins), when they differ from the pin numbers (a 3-lead SOT-23 on pads 1, 3 and 5
    /// of a SOT-23-6 → DIP 6 adapter, `AdapterSpec`); empty: pin n on pad n. The pads no pin sits on are pins of the adapter with no
    /// net (`Mount::empty_pads`).
    Adapter {
        package: String,
        pins: u16,
        width: u16,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pads: Vec<u16>,
    },
    /// A module (an Arduino Nano, a Raspberry Pi Pico) with pins of its own in two rows `width` holes apart: it goes into female pin
    /// headers soldered to the board (1×`pins / 2` each), so it comes out again and is not heated.
    Module { name: String, pins: u16, width: u16 },
    /// A surface-mount chip resistor or capacitor (1206, 0805) soldered on the copper side across two holes side by side, its ends
    /// on their pads (one may be a chip's pin's: the pull-up or the bypass capacitor right at the pin). For those used to it
    /// (`StripOptions::chips_back`); a leaded part is never put there.
    Back { size: String },
}

/// The chip size of a resistor or capacitor that can go on the copper side across two holes (2.54 mm apart): 1206 or 0805 (a
/// smaller one does not reach both pads).
pub fn back_size(c: &Component) -> Option<&'static str> {
    if !matches!(c.kind, Kind::Resistor | Kind::Capacitor) {
        return None;
    }
    let up = c.footprint.to_ascii_uppercase();
    ["1206", "0805"].into_iter().find(|s| up.contains(s))
}

/// The surface-mount sizes of two-lead parts.
const CHIP_SIZES: [&str; 14] = ["0201", "0402", "0603", "0805", "1206", "1210", "1812", "2010", "2512", "SOD-", "SMA", "SMB", "SMC", "MELF"];
/// Packages with their leads on two sides (or four, opened out to two rows on the adapter).
const TWO_ROW: [&str; 15] = ["SOIC", "SOP", "ESOP", "SSOP", "TSSOP", "MSOP", "QSOP", "HSOP", "SO-", "QFN", "DFN", "QFP", "TQFP", "LQFP", "LGA"];
/// Small packages put on a one-row adapter (a DPAK or D2PAK regulator too: its leads and its tab on pads of a one-row board).
const ONE_ROW: [&str; 9] = ["SOT-", "SC-70", "SC70", "XTAL", "SOT", "TO-252", "TO-263", "DPAK", "D2PAK"];

/// Words in a footprint's name that make it a module's (a small board of its own with pins).
const MODULES: [&str; 11] = ["ARDUINO", "NANO", "PICO", "ESP", "MODULE", "DEVKIT", "WEMOS", "TEENSY", "XIAO", "STM32", "BLUEPILL"];

/// A module's rows apart in holes when its footprint does not say: a Raspberry Pi Pico 0.7 inch, an ESP32 board 1.0 inch, an
/// Arduino Nano (and most others) 0.6 inch.
fn module_width(up: &str) -> u16 {
    if up.contains("PICO") {
        7
    } else if up.contains("ESP32") {
        10
    } else {
        6
    }
}

/// A module's name as people call it (ARDUINO NANO → Arduino Nano).
fn module_name(name: &str) -> String {
    name.split(' ')
        .map(|w| {
            let lower = w.to_ascii_lowercase();
            let mut cs = lower.chars();
            cs.next().map(|f| f.to_ascii_uppercase().to_string() + cs.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first number in `s` after its first `-` (`SOIC-8_P1.27` → 8, `SOT-23-5` → 23).
fn count_after_dash(s: &str) -> Option<u16> {
    let rest = &s[s.find('-')? + 1..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// The pins of a one-row package: SOT-23 3, SOT-23-5 5, SOT-143 4, SOT-223 3 (the tab is pin 2 again), SOT-89 3, SC-70-5 5.
fn one_row_pins(name: &str, leads: usize) -> u16 {
    let parts: Vec<&str> = name.split('-').collect();
    let n = match parts.as_slice() {
        [_, "23", n, ..] | [_, "70", n, ..] | [_, "363", n, ..] => n.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok(),
        [_, "23", ..] | [_, "223", ..] | [_, "89", ..] => Some(3),
        [_, "143", ..] => Some(4),
        [_, "363", ..] => Some(6),
        _ => None,
    };
    n.unwrap_or(0).max(leads as u16)
}

/// How the part goes onto a board built by hand; `leads` is how many of its pins have a lead.
pub fn mount_of(c: &Component, leads: usize) -> Mount {
    let fp = if c.footprint.is_empty() { c.kind.default_footprint() } else { c.footprint.clone() };
    let up = fp.to_ascii_uppercase();
    let name = up.split('_').next().unwrap_or(&up).to_string();
    if leads <= 2 {
        if !CHIP_SIZES.iter().any(|t| up.contains(t)) && !name.starts_with("XTAL") {
            return Mount::Direct;
        }
        let leaded_twin = matches!(c.kind, Kind::Resistor | Kind::Capacitor | Kind::Inductor | Kind::Diode | Kind::Led) || matches!(name.as_str(), "R" | "C" | "L" | "LED" | "D" | "CP");
        return if leaded_twin { Mount::Leaded } else { Mount::Adapter { package: fp.split('_').take(2).collect::<Vec<_>>().join("_"), pins: 2, width: 0, pads: vec![] } };
    }
    // a module: its footprint names a module and its pins as DIP<n> (ARDUINO_NANO_DIP30; a display's SEG7_0.56_DIP10 is not one)
    if let Some(pins) = up.split('_').skip(1).find_map(|t| t.strip_prefix("DIP")?.parse::<u16>().ok()).filter(|_| MODULES.iter().any(|m| up.contains(m))) {
        let width = up.split('_').find_map(|t| t.strip_prefix('W')?.parse::<f32>().ok()).map(|w| (w / 2.54).round() as u16).unwrap_or_else(|| module_width(&up));
        let name = fp.split('_').take_while(|t| !t.to_ascii_uppercase().starts_with("DIP")).collect::<Vec<_>>().join(" ");
        return Mount::Module { name: module_name(&name), pins: pins.max(leads as u16) + pins % 2, width };
    }
    if name.starts_with("DIP-") {
        let pins = count_after_dash(&name).unwrap_or(leads as u16).max(leads as u16);
        // the row spacing from the name (DIP-28_W15.24), 0.3 inch when it does not say
        let width = up.split('_').find_map(|t| t.strip_prefix('W')?.parse::<f32>().ok()).map(|w| (w / 2.54).round() as u16).unwrap_or(3).max(3);
        return Mount::Socket { pins: pins + pins % 2, width };
    }
    if TWO_ROW.iter().any(|t| name.starts_with(t)) {
        let pins = count_after_dash(&name).unwrap_or(0).max(leads as u16);
        let pins = pins + pins % 2;
        let width = if name.starts_with(['Q', 'D', 'T', 'L']) && !name.starts_with("TSSOP") {
            match pins {
                0..=20 => 3,
                21..=64 => 6,
                _ => 10,
            }
        } else if pins <= 20 {
            3
        } else {
            6
        };
        return Mount::Adapter { package: name, pins, width, pads: vec![] };
    }
    if ONE_ROW.iter().any(|t| name.starts_with(t)) {
        let pins = if name.starts_with("XTAL") { (leads as u16).max(4) } else { one_row_pins(&name, leads) };
        let package = if name.starts_with("XTAL") { fp.split('_').take(2).collect::<Vec<_>>().join("_") } else { name };
        return Mount::Adapter { package, pins, width: 0, pads: vec![] };
    }
    Mount::Direct
}

impl Mount {
    /// The holes between the two rows of a socket or a two-row adapter (3 = 0.3 inch); None for one row or two leads.
    pub fn width(&self) -> Option<u16> {
        match self {
            Mount::Socket { width, .. } | Mount::Module { width, .. } => Some(*width),
            Mount::Adapter { width, .. } if *width > 0 => Some(*width),
            _ => None,
        }
    }

    /// A one-row adapter (a SIP).
    pub fn one_row(&self) -> bool {
        matches!(self, Mount::Adapter { width: 0, pins, .. } if *pins > 2)
    }

    /// Where each lead sits on the socket or the adapter: the number of places, and each lead's place (from 0, pin 1 first),
    /// from the leads' pin numbers. A part without a socket or an adapter, or whose pins are not all numbers within the places,
    /// takes its leads in their order.
    pub fn slots(&self, leads: &[(String, String)]) -> (usize, Vec<usize>) {
        let places = match self {
            Mount::Socket { pins, .. } | Mount::Adapter { pins, .. } | Mount::Module { pins, .. } => *pins as usize,
            _ => 0,
        };
        let numbers: Option<Vec<usize>> = match self {
            // a chip pin by the pad it sits on (by its place in the list when it is not a number); an empty pad by its own number
            Mount::Adapter { pads, .. } if !pads.is_empty() => leads
                .iter()
                .enumerate()
                .map(|(i, (p, _))| match p.strip_prefix(EMPTY_PAD) {
                    Some(n) => n.parse::<usize>().ok(),
                    None => pads.get(p.parse::<usize>().map_or(i, |n| n.wrapping_sub(1))).map(|n| *n as usize),
                })
                .map(|n| n.filter(|n| *n >= 1 && *n <= places))
                .collect(),
            _ => leads.iter().map(|(p, _)| p.parse::<usize>().ok().filter(|n| *n >= 1 && *n <= places)).collect(),
        };
        match numbers {
            Some(v) if places >= leads.len() && places > 0 => (places, v.into_iter().map(|n| n - 1).collect()),
            _ => (leads.len(), (0..leads.len()).collect()),
        }
    }

    /// The adapter's pads no chip pin sits on, when the pads are given (`pads`): pins of the adapter with no net, which still take
    /// their holes (`breadboard::read` adds them as the part's leads `pad<n>`).
    pub fn empty_pads(&self) -> Vec<u16> {
        match self {
            Mount::Adapter { pins, pads, .. } if !pads.is_empty() => (1..=*pins).filter(|n| !pads.contains(n)).collect(),
            _ => vec![],
        }
    }

    /// One line on how the part goes on (empty for a part that goes straight in).
    pub fn describe(&self) -> String {
        match self {
            Mount::Direct => String::new(),
            Mount::Socket { pins, width } => format!("丸ピン IC ソケット {pins} ピン ({}) に差す", inches(*width)),
            Mount::Leaded => "同じ値のリード部品で組む".into(),
            Mount::Wired => "チップの両端にリード線 (すずめっき線) をはんだ付けして、穴に差す".into(),
            Mount::Adapter { package, pins, width: 0, .. } if *pins <= 2 => format!("{package} を 2 ピンの変換基板に載せる"),
            Mount::Adapter { package, pins, width: 0, pads } => {
                format!("{package} を {pins} ピンの SIP 変換基板{}に載せ、丸ピンの連結ソケット 1×{pins} に差す{}", on_pads(pads), self.empty_note())
            }
            Mount::Adapter { package, pins, width, pads } => {
                format!("{package} を DIP {pins} ピン ({}) の変換基板{}に載せ、丸ピンの連結ソケット 1×{} を 2 本に差す{}", inches(*width), on_pads(pads), pins / 2, self.empty_note())
            }
            Mount::Module { name, pins, width } => format!("{name} を、基板にはんだ付けしたメスのピンヘッダ 1×{} 2 本 ({}) に差す", pins / 2, inches(*width)),
            Mount::Back { size } => format!("{size} のチップ部品を、裏 (はんだの面) で隣り合う 2 つの穴にまたがせてはんだ付けする"),
        }
    }
}

impl Mount {
    /// " (パッド 2・4・6 は空き)" for the pads no pin sits on.
    fn empty_note(&self) -> String {
        let e = self.empty_pads();
        if e.is_empty() { String::new() } else { format!(" (パッド {} は空き)", dots(&e)) }
    }
}

/// The name of a lead that stands for an adapter's pad with no chip pin on it (`pad4`): no net, but it takes its hole.
pub const EMPTY_PAD: &str = "pad";

/// "のパッド 1・3・5" when the pads are given.
fn on_pads(pads: &[u16]) -> String {
    if pads.is_empty() { String::new() } else { format!("のパッド {} ", dots(pads)) }
}

fn dots(v: &[u16]) -> String {
    v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("・")
}

/// A row spacing in holes as inches (3 → 0.3 インチ幅).
fn inches(width: u16) -> String {
    format!("{:.1} インチ幅", width as f32 * 0.1)
}

/// What to get for the sockets and the adapters: (item, how many, the parts), one line per kind of item.
pub fn shopping(parts: &[(String, Mount)]) -> Vec<(String, usize, Vec<String>)> {
    let mut out: Vec<(String, usize, Vec<String>)> = vec![];
    let mut add = |item: String, n: usize, refdes: &str| match out.iter_mut().find(|(i, _, _)| *i == item) {
        Some(row) => {
            row.1 += n;
            if !row.2.iter().any(|r| r == refdes) {
                row.2.push(refdes.to_string());
            }
        }
        None => out.push((item, n, vec![refdes.to_string()])),
    };
    for (r, m) in parts {
        match m {
            Mount::Direct | Mount::Back { .. } => {}
            Mount::Socket { pins, width } => add(format!("丸ピン IC ソケット {pins} ピン ({})", inches(*width)), 1, r),
            Mount::Leaded => add("リード部品に替える (チップ部品の代わり)".into(), 1, r),
            Mount::Wired => add("チップにリード線を付ける (すずめっき線 2 本ずつ)".into(), 1, r),
            Mount::Module { pins, .. } => add(format!("メスのピンヘッダ 1×{}", pins / 2), 2, r),
            Mount::Adapter { package, pins, width, .. } => {
                if *pins <= 2 {
                    add(format!("{package} の 2 ピン変換基板"), 1, r);
                } else if *width == 0 {
                    add(format!("{package} → SIP {pins} ピンの変換基板"), 1, r);
                    add(format!("丸ピン連結ソケット 1×{pins}"), 1, r);
                } else {
                    add(format!("{package} → DIP {pins} ピン ({}) の変換基板", inches(*width)), 1, r);
                    add(format!("丸ピン連結ソケット 1×{}", pins / 2), 2, r);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: Kind, footprint: &str) -> Component {
        let mut s = crate::Schematic::default();
        s.add(kind, (0, 0), 0);
        let mut c = s.components.remove(0);
        c.footprint = footprint.into();
        c
    }

    /// One row per footprint: how it goes on and where its leads sit.
    #[test]
    fn mounts_from_footprints() {
        let cases: [(Kind, &str, usize, Mount); 18] = [
            (Kind::Resistor, "R_0805", 2, Mount::Leaded),
            (Kind::Resistor, "R_Axial_10.16", 2, Mount::Direct),
            (Kind::Custom, "XTAL_3225", 2, Mount::Adapter { package: "XTAL_3225".into(), pins: 2, width: 0, pads: vec![] }),
            (Kind::Custom, "XTAL_3225", 4, Mount::Adapter { package: "XTAL_3225".into(), pins: 4, width: 0, pads: vec![] }),
            (Kind::Custom, "DIP-14_W7.62", 14, Mount::Socket { pins: 14, width: 3 }),
            (Kind::Custom, "DIP-40_W15.24", 40, Mount::Socket { pins: 40, width: 6 }),
            (Kind::Custom, "SOIC-8_P1.27", 8, Mount::Adapter { package: "SOIC-8".into(), pins: 8, width: 3, pads: vec![] }),
            (Kind::Custom, "QFN-16_4x4_EP", 12, Mount::Adapter { package: "QFN-16".into(), pins: 16, width: 3, pads: vec![] }),
            (Kind::Custom, "TQFP-32_7x7_P0.8", 32, Mount::Adapter { package: "TQFP-32".into(), pins: 32, width: 6, pads: vec![] }),
            (Kind::Custom, "SOT-23-5_P0.95", 5, Mount::Adapter { package: "SOT-23-5".into(), pins: 5, width: 0, pads: vec![] }),
            (Kind::Custom, "SOT-223", 3, Mount::Adapter { package: "SOT-223".into(), pins: 3, width: 0, pads: vec![] }),
            (Kind::Custom, "TO-220-3", 3, Mount::Direct),
            (Kind::Custom, "TO-252", 3, Mount::Adapter { package: "TO-252".into(), pins: 3, width: 0, pads: vec![] }),
            (Kind::Custom, "D2PAK", 3, Mount::Adapter { package: "D2PAK".into(), pins: 3, width: 0, pads: vec![] }),
            // modules in female headers: the rows from the footprint, else by the module
            (Kind::Custom, "ARDUINO_NANO_DIP30", 30, Mount::Module { name: "Arduino Nano".into(), pins: 30, width: 6 }),
            (Kind::Custom, "RPI_PICO_DIP40", 40, Mount::Module { name: "Rpi Pico".into(), pins: 40, width: 7 }),
            (Kind::Custom, "MY_MODULE_DIP16_W10.16", 16, Mount::Module { name: "My Module".into(), pins: 16, width: 4 }),
            (Kind::Custom, "SEG7_0.56_DIP10", 10, Mount::Direct),
        ];
        for (kind, fp, leads, want) in cases {
            assert_eq!(mount_of(&part(kind, fp), leads), want, "{fp}");
        }
        // the default footprint of a basic part counts: an NPN is a SOT-23
        assert_eq!(mount_of(&part(Kind::Npn, ""), 3), Mount::Adapter { package: "SOT-23".into(), pins: 3, width: 0, pads: vec![] });
    }

    #[test]
    fn leads_sit_by_their_pin_numbers() {
        let pins = |v: &[&str]| v.iter().map(|p| (p.to_string(), String::new())).collect::<Vec<_>>();
        let qfn = Mount::Adapter { package: "QFN-16".into(), pins: 16, width: 3, pads: vec![] };
        assert_eq!(qfn.slots(&pins(&["1", "2", "13", "15"])), (16, vec![0, 1, 12, 14]));
        // names that are not numbers: in their order
        assert_eq!(Mount::Adapter { package: "SOT-23".into(), pins: 3, width: 0, pads: vec![] }.slots(&pins(&["C", "B", "E"])), (3, vec![0, 1, 2]));
        assert_eq!(Mount::Direct.slots(&pins(&["1", "5"])), (2, vec![0, 1]));
        let list = shopping(&[("U1".into(), qfn.clone()), ("U2".into(), qfn), ("R1".into(), Mount::Leaded)]);
        assert_eq!(list[0], ("QFN-16 → DIP 16 ピン (0.3 インチ幅) の変換基板".into(), 2, vec!["U1".into(), "U2".into()]));
        assert_eq!(list[1].1, 4, "two socket strips for each two-row adapter");
        let nano = Mount::Module { name: "Arduino Nano".into(), pins: 30, width: 6 };
        assert_eq!(shopping(&[("U1".into(), nano.clone())]), [("メスのピンヘッダ 1×15".to_string(), 2, vec!["U1".to_string()])]);
        assert!(nano.describe().contains("メスのピンヘッダ 1×15 2 本 (0.6 インチ幅)"), "{}", nano.describe());
    }

    /// An adapter chosen with the pad of each pin: each lead at its pad's place (DIP numbering), the empty pads named, the line to
    /// read; a pad list that does not fit leaves the part to its footprint.
    #[test]
    fn leads_sit_on_their_chosen_pads() {
        let pins = |v: &[&str]| v.iter().map(|p| (p.to_string(), String::new())).collect::<Vec<_>>();
        let sot = Mount::Adapter { package: "SOT-23".into(), pins: 6, width: 2, pads: vec![1, 3, 5] };
        assert_eq!(sot.empty_pads(), [2, 4, 6]);
        assert_eq!(sot.slots(&pins(&["1", "2", "3", "pad2", "pad4", "pad6"])), (6, vec![0, 2, 4, 1, 3, 5]));
        // pins that are not numbers: by their place in the list
        assert_eq!(sot.slots(&pins(&["A", "B", "C"])), (6, vec![0, 2, 4]));
        assert_eq!(sot.width(), Some(2));
        assert_eq!(sot.describe(), "SOT-23 を DIP 6 ピン (0.2 インチ幅) の変換基板のパッド 1・3・5 に載せ、丸ピンの連結ソケット 1×3 を 2 本に差す (パッド 2・4・6 は空き)");
        let ldo = Mount::Adapter { package: "SOT-23-5".into(), pins: 6, width: 2, pads: vec![1, 2, 3, 4, 6] };
        assert_eq!(ldo.slots(&pins(&["1", "2", "3", "4", "5", "pad5"])), (6, vec![0, 1, 2, 3, 5, 4]));
        // the part: the chosen adapter wins over the footprint's; one that does not fit does not
        let mut d = part(Kind::Custom, "SOT-23");
        d.adapter = Some(AdapterSpec { pins: 6, width: 2, pads: vec![1, 3, 5] });
        assert_eq!(mount_for(&d, 3), sot);
        for (spec, why) in [
            (AdapterSpec { pins: 6, width: 2, pads: vec![1, 3] }, "2 個"),
            (AdapterSpec { pins: 6, width: 2, pads: vec![1, 3, 7] }, "パッド 7"),
            (AdapterSpec { pins: 6, width: 2, pads: vec![1, 3, 3] }, "同じパッド"),
            (AdapterSpec { pins: 5, width: 2, pads: vec![] }, "偶数"),
            (AdapterSpec { pins: 2, width: 0, pads: vec![] }, "少ない"),
        ] {
            assert!(spec.problem(3).is_some_and(|p| p.contains(why)), "{spec:?}: {:?}", spec.problem(3));
            d.adapter = Some(spec);
            assert_eq!(mount_for(&d, 3), mount_of(&d, 3));
        }
    }

    /// Files saved before the pads: an adapter without them loads as before, and one with no pads is saved as before.
    #[test]
    fn an_adapter_saved_before_the_pads_loads() {
        let old: Mount = serde_json::from_str(r#"{"Adapter":{"package":"SOT-23","pins":3,"width":0}}"#).unwrap();
        assert_eq!(old, Mount::Adapter { package: "SOT-23".into(), pins: 3, width: 0, pads: vec![] });
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"Adapter":{"package":"SOT-23","pins":3,"width":0}}"#);
        let new = Mount::Adapter { package: "SOT-23".into(), pins: 6, width: 2, pads: vec![1, 3, 5] };
        assert_eq!(serde_json::from_str::<Mount>(&serde_json::to_string(&new).unwrap()).unwrap(), new);
        // a part saved before has no adapter
        let mut s = crate::Schematic::default();
        s.add(Kind::Resistor, (0, 0), 0);
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("adapter"));
        assert_eq!(serde_json::from_str::<crate::Schematic>(&json).unwrap().components[0].adapter, None);
    }
}
