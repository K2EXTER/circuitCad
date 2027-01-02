//! Library part definitions: one JSON file describes a part's schematic symbol, PCB package
//! and simulation model, typically transcribed from the datasheet.

use pcb_core::footprints::Footprint;
use pcb_core::body::BodySpec;
use pcb_core::package::PackageSpec;
use sch_core::{CustomSymbol, PartRatings, PinSide, SimKind, SimModel, SymPin};
pub use sch_core::SpecRow;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE_SUFFIX: &str = ".part.json";

fn default_prefix() -> String {
    "U".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinDef {
    /// Datasheet pin number (or letter): must match a pad of the package.
    pub number: String,
    pub name: String,
    /// Omitted: the first half goes left, the rest right.
    #[serde(default)]
    pub side: Option<PinSide>,
    /// Simulation-only input (no pad): the sensor's light / field / ... stimulus, given as a voltage.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sim_only: bool,
    /// Empty places before this pin on its side of the symbol (see `SymPin::gap`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gap: u8,
    /// What the pin does electrically (`sch_core::PinKind`), for the ERC; omitted = not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<sch_core::PinKind>,
    /// The unit the pin is drawn on (`sch_core::SymPin::unit`, Q6): 0 = A; omitted = A.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unit: u8,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartDef {
    pub name: String,
    /// Group shown in the library list ("MOSFET", "オペアンプ", ...).
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub datasheet: String,
    #[serde(default = "default_prefix")]
    pub prefix: String,
    /// Value shown in the schematic; defaults to `name`.
    #[serde(default)]
    pub value: Option<String>,
    pub pins: Vec<PinDef>,
    pub package: PackageSpec,
    /// Footprint name on the PCB; defaults to `name`.
    #[serde(default)]
    pub footprint_name: Option<String>,
    /// Height of the body above the board (mm) from the data sheet: the 3D view and the case-height check use it
    /// instead of guessing from the footprint name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default)]
    pub sim: Option<SimModel>,
    /// Data sheet ratings (absolute maximum voltage / current / power and other figures).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratings: Option<PartRatings>,
    /// Draw the part as a capacitor / resistor / inductor symbol ("capacitor", "resistor", "inductor") instead of a box.
    /// Only for two pins, one on each side.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub glyph: String,
    /// The body as the data sheet draws it (a rectangle or circle with an orientation mark): the silkscreen outline of the footprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodySpec>,
    /// Where to buy it: shop id ("akizuki", "digikey", "lcsc") -> the shop's own part number. Left out when not known.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub shops: std::collections::BTreeMap<String, String>,
    /// The pads were not read from the data sheet's land pattern drawing (an estimate): the pre-order check warns until this is removed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub land_unverified: bool,
    /// The body as a triangle mesh (from a STEP file the maker publishes): the 3D view draws it instead of a guessed box.
    /// In the footprint's frame, millimetres, z = 0 on the face the part sits on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model3d: Option<pcb_core::mesh::Mesh3d>,
    /// Where `model3d` came from (the maker's STEP on this computer and how it was placed), for the board's STEP to keep its curved faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model3d_src: Option<pcb_core::mesh::ModelSource>,
    /// Gates and inputs that are alike, so their nets may trade places on the board (`ccad board swap`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap: Option<pcb_core::swap::SwapSpec>,
    /// How the chip is programmed (ISP, UART bootloader ...) and the pins each way needs: the schematic ERC checks that one way
    /// has all its pins on a connector.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programming: Vec<sch_core::ProgInterface>,
    /// The parts the data sheet recommends beside it (`sch_core::Companion`: a regulator's input and output capacitors).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companions: Vec<sch_core::Companion>,
    /// The data sheet the part was made from: its file, edition and fingerprint, and the table values read off it with their
    /// pages (候補 Q9), to check the part against a newer edition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<SheetRecord>,
    /// The symbol as drawn in the part form (`sch_core::symbol_art`): lines, circles and words instead of the standard glyph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol_art: Option<sch_core::symbol_art::SymArt>,
    /// The equivalent circuit the model was drawn as (`sch_core::model_sheet`), to go on with it later. The simulation uses `sim`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_sheet: Option<sch_core::model_sheet::ModelSheet>,
    /// Lines and circles drawn on the silkscreen by hand (mm, the footprint's frame, +y up), besides the body's outline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub silk: Vec<SilkShape>,
}

/// One piece of the silkscreen drawn by hand (`PartDef::silk`), in mm around the footprint's origin, +y up like the pads: an open
/// line, or a closed shape of corners and arcs (`pcb_core::shape::Shape`, the same as a pour's, edited the same way).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SilkShape {
    Line { a: [f64; 2], b: [f64; 2] },
    Shape { shape: pcb_core::shape::Shape },
}

impl SilkShape {
    /// The piece as the footprint's silk lines (a shape closed, its arcs as short lines).
    pub fn fp_lines(&self) -> Vec<pcb_core::footprints::FpLine> {
        use pcb_core::{footprints::FpLine, Point};
        match self {
            SilkShape::Line { a, b } => vec![FpLine { a: Point::new(a[0], a[1]), b: Point::new(b[0], b[1]) }],
            SilkShape::Shape { shape } => {
                let pts = shape.flatten();
                (0..pts.len()).map(|i| FpLine { a: pts[i], b: pts[(i + 1) % pts.len()] }).collect()
            }
        }
    }
}

/// Which data sheet a part was made from (`PartDef::sheet`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetRecord {
    /// The PDF's file name (not its path: the part may travel).
    pub file: String,
    /// The revision and date as printed ("Rev. 7", "April 2024"), when found.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rev: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// A fingerprint of the file's bytes (FNV-1a, 16 hex digits): another file has another one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fingerprint: String,
    /// The table values read off it, each with its page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<SheetValueRecord>,
}

/// One table value of a `SheetRecord`: symbol, conditions, min / typ / max in the table's unit, page (from 1).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetValueRecord {
    pub symbol: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub conditions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typ: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    pub page: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub error: bool,
    pub message: String,
    pub at: IssueAt,
}

/// The part of the definition an issue is about (the tab of the part form where it is put right).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueAt {
    /// The name, the number's letter, the symbol's shape.
    Basic,
    /// The pins, and which of them the model's terminals are.
    Pins,
    /// The pads and the body.
    Package,
    Model,
}

/// Glyphs that draw a standard body (diode, transistor ...) inside the box; the pins keep their box positions.
pub const BODY_GLYPHS: [&str; 45] = [
    "diode", "zener", "schottky", "tvs", "tvs_bi", "led", "npn", "pnp", "nmos", "pmos", "njf", "pjf", "opamp", "transformer", "battery", "ldr", "photodiode", "shunt_reg", "ac3p", "crystal", "comparator", "motor", "buzzer", "regulator",
    "gate_and", "gate_or", "gate_not", "gate_nand", "gate_nor", "gate_xor", "gate_schmitt", "gate_buffer", "ff_d", "counter", "shift_reg",
    "switch_push", "switch_spdt", "switch_dpdt", "switch_4pdt", "seg7", "bridge", "cmchoke", "triac", "scr",
    // "box" = the plain box with the pin names, whatever the name and pins suggest
    "box",
];

impl PartDef {
    pub fn footprint_name(&self) -> String {
        self.footprint_name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| self.name.clone())
    }

    pub fn default_value(&self) -> String {
        self.value.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| self.name.clone())
    }

    pub fn symbol(&self) -> CustomSymbol {
        let mut sym = self.symbol_plain();
        // a bundled part without a glyph still gets its standard symbol (and the small layout that goes with it)
        if sym.glyph.is_empty() {
            sym.glyph = sym.inferred_glyph().into();
        }
        sym
    }

    fn symbol_plain(&self) -> CustomSymbol {
        let half = self.pins.len().div_ceil(2);
        CustomSymbol {
            name: self.name.clone(),
            prefix: self.prefix.clone(),
            pins: self
                .pins
                .iter()
                .enumerate()
                .map(|(i, p)| SymPin {
                    number: p.number.clone(),
                    name: p.name.clone(),
                    side: p.side.unwrap_or(if i < half { PinSide::Left } else { PinSide::Right }),
                    sim_only: p.sim_only,
                    gap: p.gap,
                    kind: p.kind,
                    unit: p.unit,
                })
                .collect(),
            sim: self.sim.clone(),
            ratings: self.ratings.clone().filter(|r| !r.is_empty()),
            glyph: self.glyph.clone(),
            shops: self.shops.clone(),
            programming: self.programming.clone(),
            companions: self.companions.clone(),
            unit: 0,
            art: self.symbol_art.clone().filter(|a| !a.is_empty()),
        }
    }

    /// The kind of capacitor a library part is (for the tree under "コンデンサ"): 電解 / 高分子 / タンタル / フィルム /
    /// 積層セラミック, by the glyph, the name prefix (CE_ CT_ CF_) and the description. None for other parts.
    pub fn capacitor_family(&self) -> Option<&'static str> {
        if self.prefix != "C" {
            return None;
        }
        // the name prefix is checked first: a tantalum is polarised like an electrolytic (same glyph)
        if self.name.starts_with("CT_") {
            Some("タンタル")
        } else if self.glyph == "electrolytic" && self.description.contains("導電性高分子") {
            Some("高分子")
        } else if self.glyph == "electrolytic" || self.name.starts_with("CE_") {
            Some("電解")
        } else if self.name.starts_with("CF_") || self.description.contains("フィルムコンデンサ") {
            Some("フィルム")
        } else if self.glyph == "capacitor" {
            Some("積層セラミック")
        } else {
            None
        }
    }

    pub fn footprint(&self) -> Result<Footprint, String> {
        let mut fp = self.package.build(&self.footprint_name())?;
        fp.height = self.height.filter(|h| h.is_finite() && *h > 0.0);
        if let Some(b) = self.body.as_ref().filter(|b| b.w > 0.0 && (b.shape == "circle" || b.h > 0.0)) {
            fp.silk = pcb_core::body::body_lines(b, &fp.pads);
            fp.body = Some(b.clone());
        }
        fp.silk.extend(self.silk.iter().flat_map(|s| s.fp_lines()));
        Ok(fp)
    }

    /// Everything that can be checked without a simulator.
    pub fn validate(&self) -> Vec<Issue> {
        let mut v = vec![];
        let mut err = |at: IssueAt, m: String| v.push(Issue { error: true, message: m, at });
        // (all of them about the pads)
        let mut warns = vec![];

        if self.name.trim().is_empty() {
            err(IssueAt::Basic, "部品名が空です。データシートの型番などを入れてください (例: LM358、2N3904)".into());
        }
        if self.prefix.trim().is_empty() {
            err(IssueAt::Basic, "部品番号の頭文字が空です。抵抗なら R、コンデンサなら C、IC なら U のように入れてください".into());
        }
        if self.pins.is_empty() {
            err(IssueAt::Pins, "ピンがありません".into());
        }
        let mut seen = std::collections::HashSet::new();
        for p in &self.pins {
            if p.number.trim().is_empty() {
                err(IssueAt::Pins, "番号が空のピンがあります".into());
            } else if !seen.insert(p.number.as_str()) {
                err(IssueAt::Pins, format!("ピン番号 {} が重複しています", p.number));
            }
        }

        if !self.glyph.is_empty() {
            let sides: Vec<_> = self.symbol().pins.iter().map(|p| p.side).collect();
            let chip = ["capacitor", "electrolytic", "resistor", "inductor"].contains(&self.glyph.as_str());
            if chip {
                if sides.len() != 2 || !sides.contains(&PinSide::Left) || !sides.contains(&PinSide::Right) {
                    err(IssueAt::Basic, "glyph (コンデンサ・抵抗・コイルの記号) は、左右に 1 本ずつの 2 ピンの部品だけに使えます".into());
                }
            } else if !BODY_GLYPHS.contains(&self.glyph.as_str()) {
                err(IssueAt::Basic, format!("glyph「{}」は capacitor / electrolytic / resistor / inductor / {} のどれかにしてください", self.glyph, BODY_GLYPHS.join(" / ")));
            }
        }

        if let Some(b) = &self.body {
            let names: Vec<&str> = self.pins.iter().map(|p| p.number.as_str()).chain(self.pins.iter().map(|p| p.name.as_str())).collect();
            if let Err(e) = b.validate(&names) {
                err(IssueAt::Package, e);
            }
        }

        match self.footprint() {
            Err(e) => err(IssueAt::Package, format!("package: {e}")),
            Ok(fp) => {
                for p in self.pins.iter().filter(|p| !p.sim_only) {
                    if !fp.pads.iter().any(|pad| pad.pin == p.number) {
                        err(IssueAt::Package, format!("ピン {} ({}) に対応するパッドがパッケージにありません", p.number, p.name));
                    }
                }
                // one line for all of them (an 8-pin package with one op-amp drawn gave three lines)
                let loose: Vec<&str> = fp.pads.iter().filter(|pad| !self.pins.iter().any(|p| p.number == pad.pin)).map(|pad| pad.pin.as_str()).collect();
                if !loose.is_empty() {
                    warns.push(format!("パッド {} は記号のピンにありません (放熱パッドや使わないピンなら、このままで)", loose.join("・")));
                }
                // the copper between pads of different pins, corners included (the board's DRC lets anything over 0.15 mm pass)
                let tight = fp.tight_pads();
                if let Some(t) = tight.first() {
                    let more = if tight.len() > 1 { format!(" (ほかに {} 組)", tight.len() - 1) } else { String::new() };
                    warns.push(if t.thru {
                        format!(
                            "パッド {} と {} の銅の間が {:.2} mm しかありません{more}。穴のある部品は {} mm 以上が目安です (手はんだで隣とつながりやすい)。パッドを小さくするか、細長い形 (oval) にするか、角を丸めて (roundrect) ください",
                            t.a, t.b, t.gap, pcb_core::footprints::THRU_PAD_GAP
                        )
                    } else {
                        format!(
                            "パッド {} と {} の銅の間が {:.2} mm しかありません{more}。基板の発注先の多くが作れる下限 ({} mm) より狭いので、パッドを小さくしてください",
                            t.a, t.b, t.gap, pcb_core::footprints::SMD_PAD_GAP
                        )
                    });
                }
            }
        }

        if let Some(sim) = &self.sim {
            for p in &sim.pins {
                if !self.pins.iter().any(|d| &d.number == p) {
                    err(IssueAt::Pins, format!("sim.pins の {p} が記号のピンにありません"));
                }
            }
            // a model of one unit (Q6): every unit's pins in the model's order, on the symbol, as many as the model's
            let units = self.pins.iter().map(|p| p.unit).max().map_or(1, |u| u as usize + 1);
            if !sim.units.is_empty() {
                if sim.units.len() != units {
                    err(IssueAt::Pins, format!("sim.units は {} 個 (ユニットの数) にしてください (今は {} 個)", units, sim.units.len()));
                }
                for (k, u) in sim.units.iter().enumerate() {
                    if u.len() != sim.pins.len() {
                        err(IssueAt::Pins, format!("sim.units のユニット {} のピンの数 {} が sim.pins の数 {} と違います", sch_core::CustomSymbol::unit_letter(k as u8), u.len(), sim.pins.len()));
                    }
                    for p in u.iter().filter(|p| !self.pins.iter().any(|d| &&d.number == p)) {
                        err(IssueAt::Pins, format!("sim.units のユニット {} の {p} が記号のピンにありません", sch_core::CustomSymbol::unit_letter(k as u8)));
                    }
                }
            }
            let lower = sim.text.to_ascii_lowercase();
            match sim.kind {
                SimKind::Model => {
                    if sim.element.trim().is_empty() {
                        err(IssueAt::Model, "sim.element (D, Q, M, J など) が必要です".into());
                    }
                    let ok = lower.lines().any(|l| {
                        let mut t = l.split_whitespace();
                        t.next() == Some(".model") && t.next().is_some_and(|n| n.eq_ignore_ascii_case(&sim.name))
                    });
                    if !ok {
                        err(IssueAt::Model, format!("sim.text に .model {} がありません", sim.name));
                    }
                }
                SimKind::Subckt => match subckt_ports(&sim.text, &sim.name) {
                    None => err(IssueAt::Model, "sim.text に .subckt 行がありません".into()),
                    Some((name, ports)) => {
                        if !name.eq_ignore_ascii_case(&sim.name) {
                            err(IssueAt::Model, format!("sim.name {} と .subckt 名 {name} が違います", sim.name));
                        }
                        if ports != sim.pins.len() {
                            err(IssueAt::Pins, format!("サブサーキットのポート数 {ports} と sim.pins の数 {} が違います", sim.pins.len()));
                        }
                    }
                },
            }
        }
        // the pads beside the maker's land of a common package (a footprint drawn from below, a wrong pitch)
        if let Some((land, wrong)) = lands::check(self)
            && let Some(first) = wrong.first()
        {
            let more = if wrong.len() > 1 { format!(" ほか {} か所", wrong.len() - 1) } else { String::new() };
            warns.push(format!("ランドが {} の推奨 ({}) と違います: {first}{more}。上から見た図か、裏から見た図 (ピンの並びが鏡になる) かと、ピッチを確かめてください", land.package, land.from));
        }
        v.extend(warns.into_iter().map(|m| Issue { error: false, message: m, at: IssueAt::Package }));
        v
    }

    pub fn has_errors(&self) -> bool {
        self.validate().iter().any(|i| i.error)
    }
}

/// `(name, port count)` of the `.subckt` called `want` (else the first one).
fn subckt_ports(text: &str, want: &str) -> Option<(String, usize)> {
    let mut first = None;
    for line in text.lines().filter(|l| l.trim_start().to_ascii_lowercase().starts_with(".subckt")) {
        let mut t = line.split_whitespace().skip(1);
        let name = t.next()?.to_string();
        let ports = t.take_while(|w| !w.contains('=') && !w.eq_ignore_ascii_case("params:")).count();
        if name.eq_ignore_ascii_case(want) {
            return Some((name, ports));
        }
        first.get_or_insert((name, ports));
    }
    first
}

// ---------------------------------------------------------------- files

/// `%APPDATA%\circuitCad\library` (or `~/.circuitcad/library`).
pub fn default_dir() -> PathBuf {
    if let Some(a) = std::env::var_os("APPDATA") {
        return PathBuf::from(a).join("circuitCad").join("library");
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
    PathBuf::from(home).join(".circuitcad").join("library")
}

pub fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || "-_.+".contains(c) { c } else { '_' }).collect();
    format!("{safe}{FILE_SUFFIX}")
}

/// Parts found in `dir` plus one message per unreadable file.
pub fn load_dir(dir: &Path) -> (Vec<PartDef>, Vec<String>) {
    let mut parts = vec![];
    let mut errors = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return (parts, errors) };
    let mut files: Vec<PathBuf> =
        rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(FILE_SUFFIX)).collect();
    files.sort();
    for f in files {
        let label = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<PartDef>(&s).map_err(|e| e.to_string())) {
            Ok(p) => parts.push(p),
            Err(e) => errors.push(format!("{label}: {e}")),
        }
    }
    (parts, errors)
}

/// The library as the program uses it: the parts in `dir`, the user's own series in `dir` (`own_series.rs`), then every part of the
/// bundled tables (`sources.rs`) whose name no file in `dir` already uses (a user's own copy of a series part wins). The tables' parts
/// are not written to `dir`.
pub fn load_library(dir: &Path) -> (Vec<PartDef>, Vec<String>) {
    // the bundled tables are made on their own threads while the folder is read (each is made once)
    let (mut parts, mut errors) = std::thread::scope(|sc| {
        for s in sources::SOURCES {
            sc.spawn(|| (s.parts)().len());
        }
        sc.spawn(|| capfamily::bundled().len());
        load_dir(dir)
    });
    errors.extend(own_series::use_dir(dir));
    let mut have: std::collections::HashSet<String> = parts.iter().map(|p| p.name.clone()).collect();
    let own: Vec<PartDef> = own_series::parts().iter().filter(|p| !have.contains(&p.name)).cloned().collect();
    have.extend(own.iter().map(|p| p.name.clone()));
    parts.extend(own);
    parts.extend(sources::SOURCES.iter().flat_map(|s| (s.parts)()).filter(|p| !have.contains(&p.name)).cloned());
    (parts, errors)
}

/// Write the part into the library. A part name is unique there: another file that holds a part of the same name (a bundled part's
/// file is not named like the part: "TMUX1101_SOT-23-5.part.json") is replaced, not left beside the new one.
pub fn save(dir: &Path, part: &PartDef) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(file_name(&part.name));
    for e in std::fs::read_dir(dir)?.filter_map(|e| e.ok()) {
        let other = e.path();
        if other == path || !other.to_string_lossy().ends_with(FILE_SUFFIX) {
            continue;
        }
        let same = std::fs::read_to_string(&other).ok().and_then(|s| serde_json::from_str::<PartDef>(&s).ok()).is_some_and(|p| p.name == part.name);
        if same {
            std::fs::remove_file(&other)?;
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(part).map_err(std::io::Error::other)?)?;
    Ok(path)
}

/// A part file's text with its 3D body (`model3d`) set to `mesh` and nothing else touched: the field's value replaced where the file
/// has one, else the field added before the closing brace, on one line (thousands of numbers that a pretty print would spread over
/// as many lines). None when the text is not a part file written with the top-level fields indented by two spaces.
pub fn with_model3d_text(text: &str, mesh: &pcb_core::mesh::Mesh3d) -> Option<String> {
    let compact = serde_json::to_string(mesh).ok()?;
    let key = "\n  \"model3d\": ";
    let out = if let Some(at) = text.find(key) {
        let start = at + key.len();
        let mut values = serde_json::Deserializer::from_str(&text[start..]).into_iter::<serde_json::Value>();
        values.next()?.ok()?;
        let end = start + values.byte_offset();
        format!("{}{compact}{}", &text[..start], &text[end..])
    } else {
        let body = text.trim_end().strip_suffix('}')?.trim_end();
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        format!("{body},{nl}  \"model3d\": {compact}{nl}}}{nl}")
    };
    // the same part with the new body, or nothing
    let mut want: PartDef = serde_json::from_str(text).ok()?;
    want.model3d = Some(mesh.clone());
    let got: PartDef = serde_json::from_str(&out).ok()?;
    (serde_json::to_value(&got).ok()? == serde_json::to_value(&want).ok()?).then_some(out)
}

/// Puts the 3D body into the part's file in `dir` keeping the rest of the file as it was (`with_model3d_text`); a file it cannot
/// edit so is written whole (`save`).
pub fn save_model3d(dir: &Path, part: &PartDef, mesh: &pcb_core::mesh::Mesh3d) -> std::io::Result<PathBuf> {
    let path = dir.join(file_name(&part.name));
    if let Some(text) = std::fs::read_to_string(&path).ok().filter(|t| serde_json::from_str::<PartDef>(t).is_ok_and(|p| p.name == part.name)).and_then(|t| with_model3d_text(&t, mesh)) {
        std::fs::write(&path, text)?;
        return Ok(path);
    }
    let mut p = part.clone();
    p.model3d = Some(mesh.clone());
    save(dir, &p)
}

/// Delete the library files that hold the part named `name` (the file may have another name than the part, as the bundled ones do).
/// Returns how many files were removed. A bundled part stays deleted: `install_examples` remembers it was installed.
pub fn remove(dir: &Path, name: &str) -> std::io::Result<usize> {
    let mut n = 0;
    for e in std::fs::read_dir(dir)?.filter_map(|e| e.ok()) {
        let path = e.path();
        if !path.to_string_lossy().ends_with(FILE_SUFFIX) {
            continue;
        }
        let part = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<PartDef>(&s).ok());
        if part.is_some_and(|p| p.name == name) {
            std::fs::remove_file(&path)?;
            n += 1;
        }
    }
    Ok(n)
}

/// The library part a component stands for: the one of that name with that footprint (many parts share a footprint's name, and each
/// has its own pin numbers on its pads), else any part with the footprint (a circuit saved before the part got its name back).
pub fn part_for<'a>(library: &'a [PartDef], name: Option<&str>, footprint: &str) -> Option<&'a PartDef> {
    library
        .iter()
        .find(|d| Some(d.name.as_str()) == name && d.footprint_name() == footprint)
        .or_else(|| library.iter().find(|d| d.footprint_name() == footprint))
}

/// The pin-trading rules of the part named `name` (the symbol's name in the schematic): the library's own, else the built-in ones of
/// the 74HC gates (a copy in the user's library from before the rules were written has none; "74HC32D" is the 74HC32 in a SOIC).
pub fn swap_for(name: &str, lib: &[PartDef]) -> Option<pcb_core::swap::SwapSpec> {
    if let Some(spec) = lib.iter().filter(|d| d.name == name).find_map(|d| d.swap.clone()) {
        return Some(spec);
    }
    let base = name.trim_end_matches(['D', 'N']);
    let pins = |g: &[&[&str]]| g.iter().map(|gate| gate.iter().map(|p| p.to_string()).collect()).collect::<Vec<Vec<String>>>();
    // (input, input, output) four times; the inverters (input, output) six times
    let three = |g: &[&[&str]]| pcb_core::swap::SwapSpec { gates: pins(g), inputs: vec![0, 1] };
    match base {
        "74HC00" | "74HC08" | "74HC32" | "74HC86" => Some(three(&[&["1", "2", "3"], &["4", "5", "6"], &["9", "10", "8"], &["12", "13", "11"]])),
        "74HC02" => Some(three(&[&["2", "3", "1"], &["5", "6", "4"], &["8", "9", "10"], &["11", "12", "13"]])),
        "74HC04" | "74HC14" => Some(pcb_core::swap::SwapSpec { gates: pins(&[&["1", "2"], &["3", "4"], &["5", "6"], &["9", "8"], &["11", "10"], &["13", "12"]]), inputs: vec![] }),
        _ => None,
    }
}

// `EXAMPLES`, the parts that ship with the program (they are copied into the user's library once): every file of `examples/`, listed by build.rs
include!(concat!(env!("OUT_DIR"), "/examples.rs"));

/// Older bundled versions that are replaced when the user's copy is still unmodified:
/// (example name, the `sim.text` of the old version).
const LEGACY: &[(&str, &str)] = &[(
    "LM358_SOIC-8",
    ".subckt LM358 inp inn out vp vn\nRin inp inn 1Meg\nEop m 0 inp inn 100k\nRp m n 1k\nCp n 0 16u\nEo o 0 n 0 1\nRo o out 50\n.ends LM358",
)];

/// Bundled parts whose model was rebuilt, with every earlier `sim.text` and `description` they were shipped with (from the git
/// history): the op amps, the linear regulators and the TL431 rebuilt on their data sheets in 2026-11 (docs/model-policy.md).
const LEGACY_MODELS: &str = include_str!("../legacy_models.json");

#[derive(Deserialize)]
struct Shipped {
    texts: Vec<String>,
    descriptions: Vec<String>,
}

fn legacy_models() -> std::collections::HashMap<String, Shipped> {
    serde_json::from_str(LEGACY_MODELS).unwrap_or_default()
}

/// Key recorded in `.bundled` once a part has been offered its rebuilt model: it carries the fingerprint of the bundled
/// model, so that every later rebuild is offered once again (a copy that already has the current model is left as it is,
/// since only the earlier versions in `legacy_models.json` are replaced). Libraries offered the 2026-11 rebuild recorded
/// `+model2026-11`; they get the new key on the next start without any change to their files.
fn rebuilt_key(name: &str, bundled: &str) -> String {
    let sim = serde_json::from_str::<PartDef>(bundled).ok().and_then(|d| d.sim);
    let model = sim.as_ref().map(|m| model_checks::fingerprint(&m.text)).unwrap_or_default();
    // the units of a dual op amp (Q6) are offered once more, to copies whose model was already the latest
    let units = sim.as_ref().map_or(0, |m| m.units.len());
    if units > 1 { format!("{name}+model-{model}+units-{units}") } else { format!("{name}+model-{model}") }
}

/// The user's copy with the rebuilt model: only when its model is one of the earlier bundled ones (never edited). The model
/// (`sim`) is replaced; the description only when it is an earlier bundled one; the data sheet link only when there is none.
/// Everything else (pins, package, shops, ratings, notes of the user's own) is kept.
fn with_rebuilt_model(file: &Path, example: &str, bundled: &str) -> Option<PartDef> {
    let mut old = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok())?;
    let shipped = legacy_models().remove(example)?;
    let new = serde_json::from_str::<PartDef>(bundled).ok()?;
    let same_model = old.sim.as_ref().zip(new.sim.as_ref()).is_some_and(|(o, n)| o.text == n.text);
    if !old.sim.as_ref().is_some_and(|m| shipped.texts.contains(&m.text)) && !same_model {
        return None;
    }
    // the bundled part's further units (a dual op amp's second channel, Q6): taken when the copy's pins are the bundled unit A's
    let unit_a: Vec<&PinDef> = new.pins.iter().filter(|p| p.unit == 0).collect();
    let as_bundled = |a: &PinDef, b: &PinDef| a.number == b.number && a.name == b.name && a.side == b.side && a.unit == 0;
    if new.pins.len() > old.pins.len() && old.pins.len() == unit_a.len() && old.pins.iter().zip(&unit_a).all(|(a, b)| as_bundled(a, b)) {
        old.pins = new.pins.clone();
    }
    old.sim = new.sim;
    if shipped.descriptions.contains(&old.description) {
        old.description = new.description;
    }
    if old.datasheet.is_empty() {
        old.datasheet = new.datasheet;
    }
    Some(old)
}

/// Is the file on disk an unmodified copy of an older bundled version? That is the case when it
/// carries the known old model text, or when it equals the bundled part except for the category.
fn is_unmodified_legacy(file: &Path, example: &str, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    if let Some((_, text)) = LEGACY.iter().find(|(n, _)| *n == example)
        && old.sim.as_ref().is_some_and(|m| m.text == *text) {
            return true;
        }
    match serde_json::from_str::<PartDef>(bundled).map(without_origin) {
        Ok(new) => old.category.is_empty() && old == PartDef { category: String::new(), ..new },
        Err(_) => false,
    }
}

/// Bundled parts that gained a simulation model after their first release. An installed copy
/// that is still the model-less original (same pins and package, no `sim`) is replaced once;
/// the key is recorded in `.bundled` so that a later edit or deletion is respected.
/// ADR4525 and LP5907-4.5 were made in users' libraries for the bench DMM (2026-11-10) before they were bundled with a model;
/// the ADS124S08 (supplies and inputs), and the DMM's ADS124S08 in TQFP, BAV199 and TQ2-L2-5V (made in a user's library first)
/// got their models on 2026-11-21.
const MODEL_UPGRADES: &[&str] = &["NE555_DIP-8", "ADR4525_SOIC-8", "LP5907-4.5_SOT-23-5", "ADS124S08_VQFN-32", "ADS124S08_TQFP-32", "BAV199_SOT-23", "TQ2-L2-5V"];

fn upgrade_key(name: &str) -> String {
    format!("{name}+model")
}

fn is_modelless_original(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    match serde_json::from_str::<PartDef>(bundled) {
        Ok(new) => old.sim.is_none() && old == PartDef { description: old.description.clone(), sim: None, ..new },
        Err(_) => false,
    }
}

/// The part without its model's `origin` (added 2026-11-11): the one-off upgrades compare a user's file with the
/// bundled part field by field, and a copy from before the field is still the unmodified original.
fn without_origin(mut d: PartDef) -> PartDef {
    if let Some(m) = d.sim.as_mut() {
        m.origin = None;
    }
    d
}

/// Key recorded in `.bundled` once a part has been offered the model notes (`sim.limits`).
fn limits_key(name: &str) -> String {
    format!("{name}+limits")
}

/// Is the file an unmodified copy of the bundled part from before it carried model notes?
/// (Equal to the bundled part in every field except the notes.)
fn is_original_without_limits(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(mut new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    let Some(sim) = new.sim.as_mut() else { return false };
    if sim.limits.is_empty() || old.sim.as_ref().is_none_or(|m| !m.limits.is_empty()) {
        return false;
    }
    sim.limits.clear();
    old == new
}

/// Key recorded in `.bundled` once a part has been offered its data sheet ratings.
fn ratings_key(name: &str) -> String {
    format!("{name}+ratings")
}

/// Is the file an unmodified copy of the bundled part from before it carried ratings?
/// (Equal to the bundled part in every field except the ratings.)
fn is_original_without_ratings(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(mut new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    if new.ratings.is_none() || old.ratings.is_some() {
        return false;
    }
    new.ratings = None;
    old == new
}

/// Key recorded in `.bundled` once a part has been offered its 3D body (`model3d`).
fn body3d_key(name: &str) -> String {
    format!("{name}+body3d")
}

/// Is the file an unmodified copy of the bundled part from before it carried a 3D body?
/// (Equal to the bundled part in every field except `model3d`.)
fn is_original_without_body3d(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(mut new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    if new.model3d.is_none() || old.model3d.is_some() {
        return false;
    }
    new.model3d = None;
    old == new
}

/// Key recorded in `.bundled` once a part has been offered its corrected pads.
fn pads_key(name: &str) -> String {
    format!("{name}+pads")
}

/// Is the file an unmodified copy of a bundled leaded part from when its pads had no hole (drawn as surface mount)?
/// (Equal to the bundled part in every field except the package.)
fn is_original_without_holes(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    let has_hole = |d: &PartDef| matches!(&d.package, PackageSpec::Explicit { pads, .. } if pads.iter().any(|p| p.drill.is_some()));
    has_hole(&new) && !has_hole(&old) && old == PartDef { package: old.package.clone(), height: old.height, ..new }
}

/// Key recorded in `.bundled` once a part has been offered its wire/connector footprint (not the battery holder's).
fn wire_key(name: &str) -> String {
    format!("{name}+wire")
}

/// Is the file an unmodified copy of a bundled battery from when its pads were those of the 77 mm battery holder?
/// (Equal to the bundled part in every field except the package and its name.)
fn is_original_with_holder(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    old.footprint_name.as_deref() == Some("BatteryHolder_18650") && new.footprint_name.as_deref() != old.footprint_name.as_deref() && old == PartDef { package: old.package.clone(), footprint_name: old.footprint_name.clone(), ..new }
}

/// Key recorded in `.bundled` once a part has been offered its ripple current and life.
fn ripple_key(name: &str) -> String {
    format!("{name}+ripple")
}

/// Is the file an unmodified copy of the bundled part from before it carried ripple current and life?
/// (Equal to the bundled part in every field except the ratings.)
fn is_original_without_ripple(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    let has = |d: &PartDef| d.ratings.as_ref().is_some_and(|r| r.ripple.is_some() || r.life.is_some());
    // the old ratings keep only what they had: the voltage
    has(&new) && !has(&old) && old == PartDef { ratings: old.ratings.clone(), ..new }
}

/// Key recorded in `.bundled` once a part has been offered its shop part numbers.
fn shops_key(name: &str) -> String {
    format!("{name}+shops")
}

/// Is the file an unmodified copy of the bundled part from before it carried shop part numbers?
/// (Equal to the bundled part in every field except the shops.)
fn is_original_without_shops(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    !new.shops.is_empty() && old.shops.is_empty() && old == PartDef { shops: Default::default(), ..new }
}

fn units_key(name: &str) -> String {
    format!("{name}+gate-units")
}

/// Is the file an unmodified copy of the bundled part from before its gates were units (Q6, 2026-11-24: a 74HC00's four NAND
/// gates as units A to D)? Equal to the bundled part in every field once the pins' units are taken away.
fn is_original_without_units(file: &Path, bundled: &str) -> bool {
    let Some(old) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<PartDef>(&t).ok()).map(without_origin) else { return false };
    let Ok(new) = serde_json::from_str::<PartDef>(bundled).map(without_origin) else { return false };
    if !new.pins.iter().any(|p| p.unit > 0) || old.pins.iter().any(|p| p.unit > 0) {
        return false;
    }
    let mut flat = new.clone();
    flat.pins.iter_mut().for_each(|p| p.unit = 0);
    old == flat
}

/// Key recorded in `.bundled` for each version of a bundled part that was offered: the fingerprint of its whole text.
fn offered_key(name: &str, text: &str) -> String {
    format!("{name}+as-{}", model_checks::fingerprint(text))
}

/// Any change to a bundled part (a refit model, a corrected note) reaches the copies that were never edited: a copy whose
/// text is one of the versions offered before is replaced by the current one. A version is offered once, so an older
/// program run after a newer one does not put its older text back, and a copy the user edited is never touched. A library
/// from before these keys records the current version without reading any file.
fn replace_unedited_copies(dir: &Path, done: &mut std::collections::BTreeSet<String>) -> std::io::Result<()> {
    let mut offered: std::collections::HashMap<&str, Vec<&str>> = Default::default();
    for key in done.iter() {
        if let Some((name, fp)) = key.split_once("+as-") {
            offered.entry(name).or_default().push(fp);
        }
    }
    let mut new_keys = Vec::new();
    for (name, text) in EXAMPLES {
        let key = offered_key(name, text);
        if done.contains(&key) {
            continue;
        }
        if let Some(earlier) = offered.get(name) {
            let file = dir.join(format!("{name}{FILE_SUFFIX}"));
            if let Ok(on_disk) = std::fs::read_to_string(&file)
                && earlier.contains(&model_checks::fingerprint(&on_disk).as_str())
            {
                std::fs::write(&file, text)?;
            }
        }
        new_keys.push(key);
    }
    done.extend(new_keys);
    Ok(())
}

/// Whether `dir` is this crate's `examples/` folder, where the bundled parts are written by hand and by `ccad fit`.
fn is_source_folder(dir: &Path) -> bool {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    matches!((dir.canonicalize(), source.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Copy bundled parts the user has not been given yet. A `.bundled` file in the library records
/// what was installed, so parts the user deleted stay deleted and edited parts are never touched.
/// (Exception: an old bundled version that was never modified is upgraded, e.g. to gain a category.)
pub fn install_examples(dir: &Path) -> std::io::Result<()> {
    // the bundled parts' own source folder (`ccad --lib crates/part-lib/examples`) is not a user library: installing into it
    // rewrote 75 parts with older upgrade paths and left a `.bundled` file (2026-12-06)
    if is_source_folder(dir) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let marker = dir.join(".bundled");
    let mut done: std::collections::BTreeSet<String> =
        std::fs::read_to_string(&marker).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let before = done.len();
    // the files written from the bundled text just now: they are the current parts, so the updates below (each of which reads the
    // file again and replaces it only when it is an earlier bundled version) have nothing to do on them. Reading them all back
    // took most of the 0.25 s of making a new library.
    let mut fresh: std::collections::HashSet<PathBuf> = Default::default();
    for (name, text) in EXAMPLES {
        if done.contains(*name) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !file.exists() || is_unmodified_legacy(&file, name, text) {
            std::fs::write(&file, text)?;
            fresh.insert(file);
        }
        done.insert(name.to_string());
    }
    // parts whose model was rebuilt (on their data sheets): each rebuild offered once, only to a copy with an earlier model
    for name in legacy_models().keys() {
        let Some((_, text)) = EXAMPLES.iter().find(|(n, _)| n == name) else { continue };
        let key = rebuilt_key(name, text);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists()
            && let Some(part) = with_rebuilt_model(&file, name, text)
            && let Ok(json) = serde_json::to_string_pretty(&part)
        {
            std::fs::write(&file, json)?;
        }
        done.insert(key);
    }
    for name in MODEL_UPGRADES {
        let key = upgrade_key(name);
        if done.contains(&key) {
            continue;
        }
        if let Some((_, text)) = EXAMPLES.iter().find(|(n, _)| n == name) {
            let file = dir.join(format!("{name}{FILE_SUFFIX}"));
            if !fresh.contains(&file) && file.exists() && is_modelless_original(&file, text) {
                std::fs::write(&file, text)?;
            }
        }
        done.insert(key);
    }
    // parts that gained their model notes after the first release: replaced once while unmodified
    for (name, text) in EXAMPLES {
        let key = limits_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_without_limits(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // parts that gained their data sheet ratings after the first release: replaced once while unmodified
    for (name, text) in EXAMPLES {
        let key = ratings_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_without_ratings(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // leaded parts whose pads first came without holes: replaced once while unmodified
    for (name, text) in EXAMPLES {
        let key = pads_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_without_holes(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // 18650 cells that came with the battery holder's pads: replaced once while unmodified
    for (name, text) in EXAMPLES {
        let key = wire_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_with_holder(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // capacitors that gained their ripple current and life: replaced once while unmodified
    for (name, text) in EXAMPLES {
        let key = ripple_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_without_ripple(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // parts that gained their shop part numbers: replaced once while unmodified
    for (name, text) in EXAMPLES {
        let key = shops_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_without_shops(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // parts that gained a 3D body (built from a SolidCraft template, 2026-11-16): replaced once while unmodified
    for (name, text) in EXAMPLES {
        let key = body3d_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_without_body3d(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // gate ICs whose gates became units (Q6): replaced once while unmodified (the placed parts keep their own one-block copies)
    for (name, text) in EXAMPLES {
        let key = units_key(name);
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && file.exists() && is_original_without_units(&file, text) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    // whatever the steps above left behind: a copy that is some earlier bundled version, or a mix of them, field by field
    // (`shipped.rs`). Once per version of the part
    for (name, seen) in shipped::table() {
        let Some((_, text)) = EXAMPLES.iter().find(|(n, _)| *n == name) else { continue };
        let key = format!("{name}+fields-{}", model_checks::fingerprint(text));
        if done.contains(&key) {
            continue;
        }
        let file = dir.join(format!("{name}{FILE_SUFFIX}"));
        if !fresh.contains(&file) && std::fs::read_to_string(&file).is_ok_and(|t| shipped::is_unedited_earlier(&t, text, &seen)) {
            std::fs::write(&file, text)?;
        }
        done.insert(key);
    }
    replace_unedited_copies(dir, &mut done)?;
    if done.len() != before || !marker.exists() {
        std::fs::write(&marker, done.into_iter().collect::<Vec<_>>().join("\n"))?;
    }
    Ok(())
}

pub mod hand_board;
pub mod bundle;
pub mod capfamily;
pub mod leadcap;
pub mod mlcc;
pub mod choose;
pub mod coil;
pub mod diode;
pub mod drumfam;
pub mod esdarray;
pub mod elcap;
pub mod isodcdc;
pub mod fit;
pub mod model_draw;
pub use model_draw::{model_elements, model_terminals};
pub mod easyeda;
pub mod kicad;
mod kicad_pad;
pub mod kicad_art;
pub mod kicad_import;
pub mod kicad_sch;
pub mod ltspice;
pub mod ltspice_expr;
pub mod ltspice_import;
pub mod vendorzip;
pub mod model_checks;
pub mod passive;
pub mod placed;
pub mod ptc;
pub mod own_series;
pub mod series;
pub mod shipped;
pub mod similar;
pub mod slide;
pub mod bead;
pub mod lands;
pub mod tables;
pub mod film;
pub mod varistor;
pub mod crd;
pub mod crystal;
pub mod relay;
pub mod ntc;
pub mod shuntref;
pub mod supervisor;
#[cfg(test)]
mod symbol_check;
pub mod rarray;
pub mod edlc;
pub mod sources;
pub mod tantalum;
pub mod templates;
pub mod thru_hole;
pub mod schottky;
pub mod mosfet;
pub mod digitr;
pub mod fitfam;
pub mod fuse;
pub mod headers;
pub mod shop_parts;
pub mod jst;
pub mod tvs;
pub mod variants;
pub mod zener;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_model_read;
#[cfg(test)]
mod winding_tests;

