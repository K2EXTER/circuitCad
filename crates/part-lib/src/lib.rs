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

    /// The kind of capacitor a library part is (for the tree under "コンデンサ"): 電解 / タンタル / フィルム /
    /// 積層セラミック, by the glyph, the name prefix (CE_ CT_ CF_) and the description. None for other parts.
    pub fn capacitor_family(&self) -> Option<&'static str> {
        if self.prefix != "C" {
            return None;
        }
        // the name prefix is checked first: a tantalum is polarised like an electrolytic (same glyph)
        if self.name.starts_with("CT_") {
            Some("タンタル")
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

/// Parts that ship with the program. They are copied into the user's library once.
pub const EXAMPLES: &[(&str, &str)] = &[
    ("NE555_DIP-8", include_str!("../examples/NE555_DIP-8.part.json")),
    ("USB_DEMO_TH", include_str!("../examples/USB_DEMO_TH.part.json")),
    ("DC_JACK_DEMO_TH", include_str!("../examples/DC_JACK_DEMO_TH.part.json")),
    ("TESTPOINT_PAD_1.5", include_str!("../examples/TESTPOINT_PAD_1.5.part.json")),
    ("TESTPOINT_THT_1.0", include_str!("../examples/TESTPOINT_THT_1.0.part.json")),
    ("AVR_ISP_2x3", include_str!("../examples/AVR_ISP_2x3.part.json")),
    ("C_100n_0603", include_str!("../examples/C_100n_0603.part.json")),
    ("C_10u_0805", include_str!("../examples/C_10u_0805.part.json")),
    ("CE_100u_16V", include_str!("../examples/CE_100u_16V.part.json")),
    ("CT_10u_16V", include_str!("../examples/CT_10u_16V.part.json")),
    ("T491B226K016AT", include_str!("../examples/T491B226K016AT.part.json")),
    ("T491A105K035AT", include_str!("../examples/T491A105K035AT.part.json")),
    ("T491A475K016AT", include_str!("../examples/T491A475K016AT.part.json")),
    ("T491A106K010AT", include_str!("../examples/T491A106K010AT.part.json")),
    ("T491A226K006AT", include_str!("../examples/T491A226K006AT.part.json")),
    ("T491B106K016AT", include_str!("../examples/T491B106K016AT.part.json")),
    ("T491B476K006AT", include_str!("../examples/T491B476K006AT.part.json")),
    ("T491B475K035AT", include_str!("../examples/T491B475K035AT.part.json")),
    ("T491B106K025AT", include_str!("../examples/T491B106K025AT.part.json")),
    ("T491C476K010AT", include_str!("../examples/T491C476K010AT.part.json")),
    ("T491C226K025AT", include_str!("../examples/T491C226K025AT.part.json")),
    ("T491C107K006AT", include_str!("../examples/T491C107K006AT.part.json")),
    ("T491C106K035AT", include_str!("../examples/T491C106K035AT.part.json")),
    ("T491D107K016AT", include_str!("../examples/T491D107K016AT.part.json")),
    ("T491D476K025AT", include_str!("../examples/T491D476K025AT.part.json")),
    ("T491D227K010AT", include_str!("../examples/T491D227K010AT.part.json")),
    ("T491D226K035AT", include_str!("../examples/T491D226K035AT.part.json")),
    ("T491D106K050AT", include_str!("../examples/T491D106K050AT.part.json")),
    ("EEUFR1C101", include_str!("../examples/EEUFR1C101.part.json")),
    ("EEUFR1C221", include_str!("../examples/EEUFR1C221.part.json")),
    ("EEUFR1C471", include_str!("../examples/EEUFR1C471.part.json")),
    ("EEUFR1C102", include_str!("../examples/EEUFR1C102.part.json")),
    ("EEUFR1E470", include_str!("../examples/EEUFR1E470.part.json")),
    ("EEUFR1E101", include_str!("../examples/EEUFR1E101.part.json")),
    ("EEUFR1E221", include_str!("../examples/EEUFR1E221.part.json")),
    ("EEUFR1E471", include_str!("../examples/EEUFR1E471.part.json")),
    ("EEUFR1E102", include_str!("../examples/EEUFR1E102.part.json")),
    ("EEUFR1V101", include_str!("../examples/EEUFR1V101.part.json")),
    ("EEUFR1H100", include_str!("../examples/EEUFR1H100.part.json")),
    ("EEUFR1H470", include_str!("../examples/EEUFR1H470.part.json")),
    ("EEUFR1H101", include_str!("../examples/EEUFR1H101.part.json")),
    ("UHE1C331MPD", include_str!("../examples/UHE1C331MPD.part.json")),
    ("UHE1C471MPD", include_str!("../examples/UHE1C471MPD.part.json")),
    ("UHE1C102MPD", include_str!("../examples/UHE1C102MPD.part.json")),
    ("UHE1C222MHD", include_str!("../examples/UHE1C222MHD.part.json")),
    ("UHE1E221MPD", include_str!("../examples/UHE1E221MPD.part.json")),
    ("UHE1E471MPD", include_str!("../examples/UHE1E471MPD.part.json")),
    ("UHE1E102MPD", include_str!("../examples/UHE1E102MPD.part.json")),
    ("UHE1V101MPD", include_str!("../examples/UHE1V101MPD.part.json")),
    ("UHE1V331MPD", include_str!("../examples/UHE1V331MPD.part.json")),
    ("UHE1H101MPD", include_str!("../examples/UHE1H101MPD.part.json")),
    ("UHE1H221MPD", include_str!("../examples/UHE1H221MPD.part.json")),
    ("UHE1H471MPD", include_str!("../examples/UHE1H471MPD.part.json")),
    ("UHE1H102MHD", include_str!("../examples/UHE1H102MHD.part.json")),
    ("16ZLJ470M8X11.5", include_str!("../examples/16ZLJ470M8X11.5.part.json")),
    ("16ZLJ1000M10X16", include_str!("../examples/16ZLJ1000M10X16.part.json")),
    ("16ZLJ2200M12.5X20", include_str!("../examples/16ZLJ2200M12.5X20.part.json")),
    ("25ZLJ470M10X12.5", include_str!("../examples/25ZLJ470M10X12.5.part.json")),
    ("25ZLJ1000M10X20", include_str!("../examples/25ZLJ1000M10X20.part.json")),
    ("35ZLJ100M6.3X11", include_str!("../examples/35ZLJ100M6.3X11.part.json")),
    ("35ZLJ330M10X12.5", include_str!("../examples/35ZLJ330M10X12.5.part.json")),
    ("35ZLJ1000M12.5X20", include_str!("../examples/35ZLJ1000M12.5X20.part.json")),
    ("50ZLJ100M8X11.5", include_str!("../examples/50ZLJ100M8X11.5.part.json")),
    ("50ZLJ220M10X12.5", include_str!("../examples/50ZLJ220M10X12.5.part.json")),
    ("50ZLJ470M10X20", include_str!("../examples/50ZLJ470M10X20.part.json")),
    ("50ZLJ1000M12.5X25", include_str!("../examples/50ZLJ1000M12.5X25.part.json")),
    ("63ZLJ100M8X11.5", include_str!("../examples/63ZLJ100M8X11.5.part.json")),
    ("EEEFK1C100R", include_str!("../examples/EEEFK1C100R.part.json")),
    ("EEEFK1E220R", include_str!("../examples/EEEFK1E220R.part.json")),
    ("EEEFK1C470P", include_str!("../examples/EEEFK1C470P.part.json")),
    ("EEEFK1E470P", include_str!("../examples/EEEFK1E470P.part.json")),
    ("EEEFK1C101P", include_str!("../examples/EEEFK1C101P.part.json")),
    ("EEEFK1E101P", include_str!("../examples/EEEFK1E101P.part.json")),
    ("EEEFK1V101P", include_str!("../examples/EEEFK1V101P.part.json")),
    ("EEEFK1C221P", include_str!("../examples/EEEFK1C221P.part.json")),
    ("EEEFK1E221P", include_str!("../examples/EEEFK1E221P.part.json")),
    ("EEEFK1C471P", include_str!("../examples/EEEFK1C471P.part.json")),
    ("EEEFK1A102P", include_str!("../examples/EEEFK1A102P.part.json")),
    ("EEEFK1H100P", include_str!("../examples/EEEFK1H100P.part.json")),
    ("EEVFK1E102Q", include_str!("../examples/EEVFK1E102Q.part.json")),
    ("UVR1C471MPD", include_str!("../examples/UVR1C471MPD.part.json")),
    ("UVR1C102MPD", include_str!("../examples/UVR1C102MPD.part.json")),
    ("UVR1C222MHD", include_str!("../examples/UVR1C222MHD.part.json")),
    ("UVR1E221MPD", include_str!("../examples/UVR1E221MPD.part.json")),
    ("UVR1E471MPD", include_str!("../examples/UVR1E471MPD.part.json")),
    ("UVR1E102MPD", include_str!("../examples/UVR1E102MPD.part.json")),
    ("UVR1E222MHD", include_str!("../examples/UVR1E222MHD.part.json")),
    ("UVR1V471MPD", include_str!("../examples/UVR1V471MPD.part.json")),
    ("UVR1V102MHD", include_str!("../examples/UVR1V102MHD.part.json")),
    ("UVR1H101MPD", include_str!("../examples/UVR1H101MPD.part.json")),
    ("UVR1H471MHD", include_str!("../examples/UVR1H471MHD.part.json")),
    ("UVR1H102MHD", include_str!("../examples/UVR1H102MHD.part.json")),
    ("UVR1J101MPD", include_str!("../examples/UVR1J101MPD.part.json")),
    ("UPW1C221MPD", include_str!("../examples/UPW1C221MPD.part.json")),
    ("UPW1C471MPD", include_str!("../examples/UPW1C471MPD.part.json")),
    ("UPW1C102MPD", include_str!("../examples/UPW1C102MPD.part.json")),
    ("UPW1E331MPD", include_str!("../examples/UPW1E331MPD.part.json")),
    ("UPW1E102MHD", include_str!("../examples/UPW1E102MHD.part.json")),
    ("UPW1V101MPD", include_str!("../examples/UPW1V101MPD.part.json")),
    ("UPW1V221MPD", include_str!("../examples/UPW1V221MPD.part.json")),
    ("UPW1V471MPD", include_str!("../examples/UPW1V471MPD.part.json")),
    ("UPW1H101MPD", include_str!("../examples/UPW1H101MPD.part.json")),
    ("UPW1H221MPD", include_str!("../examples/UPW1H221MPD.part.json")),
    ("UPW1H471MHD", include_str!("../examples/UPW1H471MHD.part.json")),
    ("UPW1J101MPD", include_str!("../examples/UPW1J101MPD.part.json")),
    ("UPW2A470MPD", include_str!("../examples/UPW2A470MPD.part.json")),
    ("SRN6045-2R2Y", include_str!("../examples/SRN6045-2R2Y.part.json")),
    ("SRN6045-3R3Y", include_str!("../examples/SRN6045-3R3Y.part.json")),
    ("SRN6045-4R7Y", include_str!("../examples/SRN6045-4R7Y.part.json")),
    ("SRN6045-6R8Y", include_str!("../examples/SRN6045-6R8Y.part.json")),
    ("SRN6045-100M", include_str!("../examples/SRN6045-100M.part.json")),
    ("74437324033", include_str!("../examples/74437324033.part.json")),
    ("LQM2HPN2R2MG0L", include_str!("../examples/LQM2HPN2R2MG0L.part.json")),
    ("SRN6045-150M", include_str!("../examples/SRN6045-150M.part.json")),
    ("SRN6045-220M", include_str!("../examples/SRN6045-220M.part.json")),
    ("SRN6045-330M", include_str!("../examples/SRN6045-330M.part.json")),
    ("SRN6045-470M", include_str!("../examples/SRN6045-470M.part.json")),
    ("SRN6045-101M", include_str!("../examples/SRN6045-101M.part.json")),
    ("SRN4018-1R0Y", include_str!("../examples/SRN4018-1R0Y.part.json")),
    ("SRN4018-2R2M", include_str!("../examples/SRN4018-2R2M.part.json")),
    ("SRN4018-3R3M", include_str!("../examples/SRN4018-3R3M.part.json")),
    ("SRN4018-4R7M", include_str!("../examples/SRN4018-4R7M.part.json")),
    ("SRN4018-6R8M", include_str!("../examples/SRN4018-6R8M.part.json")),
    ("SRN4018-100M", include_str!("../examples/SRN4018-100M.part.json")),
    ("SRN4018-150M", include_str!("../examples/SRN4018-150M.part.json")),
    ("SRN4018-220M", include_str!("../examples/SRN4018-220M.part.json")),
    ("SRN4018-330M", include_str!("../examples/SRN4018-330M.part.json")),
    ("SRN4018-470M", include_str!("../examples/SRN4018-470M.part.json")),
    ("SRN4018-101M", include_str!("../examples/SRN4018-101M.part.json")),
    ("SRR1260-2R2Y", include_str!("../examples/SRR1260-2R2Y.part.json")),
    ("SRR1260-3R3Y", include_str!("../examples/SRR1260-3R3Y.part.json")),
    ("SRR1260-4R7Y", include_str!("../examples/SRR1260-4R7Y.part.json")),
    ("SRR1260-6R8Y", include_str!("../examples/SRR1260-6R8Y.part.json")),
    ("SRR1260-100M", include_str!("../examples/SRR1260-100M.part.json")),
    ("SRR1260-150M", include_str!("../examples/SRR1260-150M.part.json")),
    ("SRR1260-220M", include_str!("../examples/SRR1260-220M.part.json")),
    ("SRR1260-330M", include_str!("../examples/SRR1260-330M.part.json")),
    ("SRR1260-470M", include_str!("../examples/SRR1260-470M.part.json")),
    ("SRR1260-101M", include_str!("../examples/SRR1260-101M.part.json")),
    ("LQH3NPNR68NJR", include_str!("../examples/LQH3NPNR68NJR.part.json")),
    ("LQH3NPN1R0MJR", include_str!("../examples/LQH3NPN1R0MJR.part.json")),
    ("LQH3NPN1R5MJR", include_str!("../examples/LQH3NPN1R5MJR.part.json")),
    ("LQH3NPN2R2MJR", include_str!("../examples/LQH3NPN2R2MJR.part.json")),
    ("LQH3NPN3R3MJR", include_str!("../examples/LQH3NPN3R3MJR.part.json")),
    ("LQH3NPN4R7MJR", include_str!("../examples/LQH3NPN4R7MJR.part.json")),
    ("LQH3NPN6R8MJR", include_str!("../examples/LQH3NPN6R8MJR.part.json")),
    ("LQH3NPN100MJR", include_str!("../examples/LQH3NPN100MJR.part.json")),
    ("LQH3NPN150MJR", include_str!("../examples/LQH3NPN150MJR.part.json")),
    ("LQH3NPN220MJR", include_str!("../examples/LQH3NPN220MJR.part.json")),
    ("LQH3NPN330MJR", include_str!("../examples/LQH3NPN330MJR.part.json")),
    ("LQH3NPN470MJR", include_str!("../examples/LQH3NPN470MJR.part.json")),
    ("VLS3015CX-1R0M-1", include_str!("../examples/VLS3015CX-1R0M-1.part.json")),
    ("VLS3015CX-2R2M-1", include_str!("../examples/VLS3015CX-2R2M-1.part.json")),
    ("VLS3015CX-3R3M-1", include_str!("../examples/VLS3015CX-3R3M-1.part.json")),
    ("VLS3015CX-4R7M-1", include_str!("../examples/VLS3015CX-4R7M-1.part.json")),
    ("VLS3015CX-6R8M-1", include_str!("../examples/VLS3015CX-6R8M-1.part.json")),
    ("VLS3015CX-100M-1", include_str!("../examples/VLS3015CX-100M-1.part.json")),
    ("VLS3015CX-220M-1", include_str!("../examples/VLS3015CX-220M-1.part.json")),
    ("VLS3015CX-470M-1", include_str!("../examples/VLS3015CX-470M-1.part.json")),
    ("VLS3015CX-101M-1", include_str!("../examples/VLS3015CX-101M-1.part.json")),
    ("VLS5045EX-1R0N", include_str!("../examples/VLS5045EX-1R0N.part.json")),
    ("VLS5045EX-2R2N", include_str!("../examples/VLS5045EX-2R2N.part.json")),
    ("VLS5045EX-3R3N", include_str!("../examples/VLS5045EX-3R3N.part.json")),
    ("VLS5045EX-4R7M", include_str!("../examples/VLS5045EX-4R7M.part.json")),
    ("VLS5045EX-6R8M", include_str!("../examples/VLS5045EX-6R8M.part.json")),
    ("VLS5045EX-100M", include_str!("../examples/VLS5045EX-100M.part.json")),
    ("VLS5045EX-150M", include_str!("../examples/VLS5045EX-150M.part.json")),
    ("VLS5045EX-220M", include_str!("../examples/VLS5045EX-220M.part.json")),
    ("VLS5045EX-330M", include_str!("../examples/VLS5045EX-330M.part.json")),
    ("VLS5045EX-470M", include_str!("../examples/VLS5045EX-470M.part.json")),
    ("VLS5045EX-101M", include_str!("../examples/VLS5045EX-101M.part.json")),
    ("GRM1882C1H102JA01", include_str!("../examples/GRM1882C1H102JA01.part.json")),
    ("GRM1882C1H103JA01", include_str!("../examples/GRM1882C1H103JA01.part.json")),
    ("CGA3E2NP01H100D080AA", include_str!("../examples/CGA3E2NP01H100D080AA.part.json")),
    ("CGA3E2NP01H220J080AA", include_str!("../examples/CGA3E2NP01H220J080AA.part.json")),
    ("CGA3E2NP01H101J080AA", include_str!("../examples/CGA3E2NP01H101J080AA.part.json")),
    ("CGA3E2NP01H102J080AA", include_str!("../examples/CGA3E2NP01H102J080AA.part.json")),
    ("CGA3E2NP01H472J080AA", include_str!("../examples/CGA3E2NP01H472J080AA.part.json")),
    ("CGA3E2NP01H103J080AA", include_str!("../examples/CGA3E2NP01H103J080AA.part.json")),
    ("CGA3E3X8R1H104K080AB", include_str!("../examples/CGA3E3X8R1H104K080AB.part.json")),
    ("CGA3E1X8L1C105K080AC", include_str!("../examples/CGA3E1X8L1C105K080AC.part.json")),
    ("CGA4J1X8L1H105K125AC", include_str!("../examples/CGA4J1X8L1H105K125AC.part.json")),
    ("CGA4J1X8L1E475K125AC", include_str!("../examples/CGA4J1X8L1E475K125AC.part.json")),
    ("CGA5L1X8L1H225K160AC", include_str!("../examples/CGA5L1X8L1H225K160AC.part.json")),
    ("CGA5L1X8L1C106K160AC", include_str!("../examples/CGA5L1X8L1C106K160AC.part.json")),
    ("GRM188R72A104KA35", include_str!("../examples/GRM188R72A104KA35.part.json")),
    ("GRM188R61C105KA12", include_str!("../examples/GRM188R61C105KA12.part.json")),
    ("GRM188R61C475KE11", include_str!("../examples/GRM188R61C475KE11.part.json")),
    ("GRM188R61C106MA73", include_str!("../examples/GRM188R61C106MA73.part.json")),
    ("GRM188R61A226ME15", include_str!("../examples/GRM188R61A226ME15.part.json")),
    ("GRM21BR72A104KAC4", include_str!("../examples/GRM21BR72A104KAC4.part.json")),
    ("GRM21BR71C105KA01", include_str!("../examples/GRM21BR71C105KA01.part.json")),
    ("GRM21BR71C475KE51", include_str!("../examples/GRM21BR71C475KE51.part.json")),
    ("GRM21BR61E106KA73", include_str!("../examples/GRM21BR61E106KA73.part.json")),
    ("GRM21BR61C226ME44", include_str!("../examples/GRM21BR61C226ME44.part.json")),
    ("CF_100n_63V", include_str!("../examples/CF_100n_63V.part.json")),
    ("L_10u_0805", include_str!("../examples/L_10u_0805.part.json")),
    ("R_10k_0603", include_str!("../examples/R_10k_0603.part.json")),
    ("1N4148", include_str!("../examples/1N4148.part.json")),
    ("LM358_SOIC-8", include_str!("../examples/LM358_SOIC-8.part.json")),
    ("TL072_SOIC-8", include_str!("../examples/TL072_SOIC-8.part.json")),
    ("ADA4522-1_SOIC-8", include_str!("../examples/ADA4522-1_SOIC-8.part.json")),
    ("MCP6002_SOIC-8", include_str!("../examples/MCP6002_SOIC-8.part.json")),
    ("MCP6001_SOT-23-5", include_str!("../examples/MCP6001_SOT-23-5.part.json")),
    ("2N7000_TO-92", include_str!("../examples/2N7000_TO-92.part.json")),
    ("AO3400A_SOT-23", include_str!("../examples/AO3400A_SOT-23.part.json")),
    ("AO3401A_SOT-23", include_str!("../examples/AO3401A_SOT-23.part.json")),
    ("2N3904_TO-92", include_str!("../examples/2N3904_TO-92.part.json")),
    ("2SC1815_TO-92", include_str!("../examples/2SC1815_TO-92.part.json")),
    ("2N3906_TO-92", include_str!("../examples/2N3906_TO-92.part.json")),
    ("BC547_TO-92", include_str!("../examples/BC547_TO-92.part.json")),
    ("BC337_TO-92", include_str!("../examples/BC337_TO-92.part.json")),
    ("BC557_TO-92", include_str!("../examples/BC557_TO-92.part.json")),
    ("BC556B_TO-92", include_str!("../examples/BC556B_TO-92.part.json")),
    ("1N4001_DO-41", include_str!("../examples/1N4001_DO-41.part.json")),
    ("1N5818_DO-41", include_str!("../examples/1N5818_DO-41.part.json")),
    ("1N5819_DO-41", include_str!("../examples/1N5819_DO-41.part.json")),
    ("1N4733A_DO-41", include_str!("../examples/1N4733A_DO-41.part.json")),
    ("1N4730A_DO-41", include_str!("../examples/1N4730A_DO-41.part.json")),
    ("1N4731A_DO-41", include_str!("../examples/1N4731A_DO-41.part.json")),
    ("1N4732A_DO-41", include_str!("../examples/1N4732A_DO-41.part.json")),
    ("1N4734A_DO-41", include_str!("../examples/1N4734A_DO-41.part.json")),
    ("1N4735A_DO-41", include_str!("../examples/1N4735A_DO-41.part.json")),
    ("1N4736A_DO-41", include_str!("../examples/1N4736A_DO-41.part.json")),
    ("1N4737A_DO-41", include_str!("../examples/1N4737A_DO-41.part.json")),
    ("1N4738A_DO-41", include_str!("../examples/1N4738A_DO-41.part.json")),
    ("1N4739A_DO-41", include_str!("../examples/1N4739A_DO-41.part.json")),
    ("1N4740A_DO-41", include_str!("../examples/1N4740A_DO-41.part.json")),
    ("1N4744A_DO-41", include_str!("../examples/1N4744A_DO-41.part.json")),
    ("1N4746A_DO-41", include_str!("../examples/1N4746A_DO-41.part.json")),
    ("1N4747A_DO-41", include_str!("../examples/1N4747A_DO-41.part.json")),
    ("1N4749A_DO-41", include_str!("../examples/1N4749A_DO-41.part.json")),
    ("1N4729A_DO-41", include_str!("../examples/1N4729A_DO-41.part.json")),
    ("1N4741A_DO-41", include_str!("../examples/1N4741A_DO-41.part.json")),
    ("1N4743A_DO-41", include_str!("../examples/1N4743A_DO-41.part.json")),
    ("1N4745A_DO-41", include_str!("../examples/1N4745A_DO-41.part.json")),
    ("1N4748A_DO-41", include_str!("../examples/1N4748A_DO-41.part.json")),
    ("1N4750A_DO-41", include_str!("../examples/1N4750A_DO-41.part.json")),
    ("1N4751A_DO-41", include_str!("../examples/1N4751A_DO-41.part.json")),
    ("1N4752A_DO-41", include_str!("../examples/1N4752A_DO-41.part.json")),
    ("1N4753A_DO-41", include_str!("../examples/1N4753A_DO-41.part.json")),
    ("1N4754A_DO-41", include_str!("../examples/1N4754A_DO-41.part.json")),
    ("1N4755A_DO-41", include_str!("../examples/1N4755A_DO-41.part.json")),
    ("1N4756A_DO-41", include_str!("../examples/1N4756A_DO-41.part.json")),
    ("1N4757A_DO-41", include_str!("../examples/1N4757A_DO-41.part.json")),
    ("1N4758A_DO-41", include_str!("../examples/1N4758A_DO-41.part.json")),
    ("1N4759A_DO-41", include_str!("../examples/1N4759A_DO-41.part.json")),
    ("1N4760A_DO-41", include_str!("../examples/1N4760A_DO-41.part.json")),
    ("1N4761A_DO-41", include_str!("../examples/1N4761A_DO-41.part.json")),
    ("LM7805_TO-220", include_str!("../examples/LM7805_TO-220.part.json")),
    ("L78L05_TO-92", include_str!("../examples/L78L05_TO-92.part.json")),
    ("AMS1117-3.3_SOT-223", include_str!("../examples/AMS1117-3.3_SOT-223.part.json")),
    ("ATmega328P-AU_TQFP-32", include_str!("../examples/ATmega328P-AU_TQFP-32.part.json")),
    ("ATmega2560-16AU_TQFP-100", include_str!("../examples/ATmega2560-16AU_TQFP-100.part.json")),
    ("R5F104LHAFB_LFQFP-64", include_str!("../examples/R5F104LHAFB_LFQFP-64.part.json")),
    ("R5F104LHAFA_LQFP-64", include_str!("../examples/R5F104LHAFA_LQFP-64.part.json")),
    ("CH340G_SOIC-16", include_str!("../examples/CH340G_SOIC-16.part.json")),
    // ADI USB isolators: full/low speed (3160, 4160) and USB 2.0 high speed (316x, 416x)
    ("ADuM3160BRWZ_SOIC-16W", include_str!("../examples/ADuM3160BRWZ_SOIC-16W.part.json")),
    ("ADuM4160BRWZ_SOIC-16W", include_str!("../examples/ADuM4160BRWZ_SOIC-16W.part.json")),
    ("ADuM3165BRSZ_SSOP-20", include_str!("../examples/ADuM3165BRSZ_SSOP-20.part.json")),
    ("ADuM3166BRSZ_SSOP-20", include_str!("../examples/ADuM3166BRSZ_SSOP-20.part.json")),
    ("ADuM4165BRIZ_SOIC-20W", include_str!("../examples/ADuM4165BRIZ_SOIC-20W.part.json")),
    ("ADuM4166BRIZ_SOIC-20W", include_str!("../examples/ADuM4166BRIZ_SOIC-20W.part.json")),
    ("SN65HVD72DR_SOIC-8", include_str!("../examples/SN65HVD72DR_SOIC-8.part.json")),
    ("SN65HVD75DR_SOIC-8", include_str!("../examples/SN65HVD75DR_SOIC-8.part.json")),
    ("SN75176BDR_SOIC-8", include_str!("../examples/SN75176BDR_SOIC-8.part.json")),
    ("TJA1051T_SOIC-8", include_str!("../examples/TJA1051T_SOIC-8.part.json")),
    ("TJA1051T-3_SOIC-8", include_str!("../examples/TJA1051T-3_SOIC-8.part.json")),
    ("SN65HVD230DR_SOIC-8", include_str!("../examples/SN65HVD230DR_SOIC-8.part.json")),
    ("MAX3232IDR_SOIC-16", include_str!("../examples/MAX3232IDR_SOIC-16.part.json")),
    ("CD4051BM_SOIC-16", include_str!("../examples/CD4051BM_SOIC-16.part.json")),
    ("CD4052BM_SOIC-16", include_str!("../examples/CD4052BM_SOIC-16.part.json")),
    ("CD4053BM_SOIC-16", include_str!("../examples/CD4053BM_SOIC-16.part.json")),
    ("24LC256-I-SN_SOIC-8", include_str!("../examples/24LC256-I-SN_SOIC-8.part.json")),
    ("CAT24C256WI-GT3_SOIC-8", include_str!("../examples/CAT24C256WI-GT3_SOIC-8.part.json")),
    ("PCF8563T-5_SOIC-8", include_str!("../examples/PCF8563T-5_SOIC-8.part.json")),
    ("W25Q128JVSIQ_SOIC-8W", include_str!("../examples/W25Q128JVSIQ_SOIC-8W.part.json")),
    ("PCF8574DWR_SOIC-16W", include_str!("../examples/PCF8574DWR_SOIC-16W.part.json")),
    ("INA219AIDR_SOIC-8", include_str!("../examples/INA219AIDR_SOIC-8.part.json")),
    ("XTAL_16MHz_3225", include_str!("../examples/XTAL_16MHz_3225.part.json")),
    ("XTAL_12MHz_3225", include_str!("../examples/XTAL_12MHz_3225.part.json")),
    ("74HC04_DIP-14", include_str!("../examples/74HC04_DIP-14.part.json")),
    ("74HC14_DIP-14", include_str!("../examples/74HC14_DIP-14.part.json")),
    ("74HC00_DIP-14", include_str!("../examples/74HC00_DIP-14.part.json")),
    ("74HC08_DIP-14", include_str!("../examples/74HC08_DIP-14.part.json")),
    ("74HC32_DIP-14", include_str!("../examples/74HC32_DIP-14.part.json")),
    ("74HC86_DIP-14", include_str!("../examples/74HC86_DIP-14.part.json")),
    ("74HC02_DIP-14", include_str!("../examples/74HC02_DIP-14.part.json")),
    ("74HC74_DIP-14", include_str!("../examples/74HC74_DIP-14.part.json")),
    ("TP4056_ESOP-8", include_str!("../examples/TP4056_ESOP-8.part.json")),
    ("TP5100_QFN-16", include_str!("../examples/TP5100_QFN-16.part.json")),
    ("IP2332_ESOP-8", include_str!("../examples/IP2332_ESOP-8.part.json")),
    ("MCP73831_SOT-23-5", include_str!("../examples/MCP73831_SOT-23-5.part.json")),
    ("1N4007_DO-41", include_str!("../examples/1N4007_DO-41.part.json")),
    ("1N4002_DO-41", include_str!("../examples/1N4002_DO-41.part.json")),
    ("1N4003_DO-41", include_str!("../examples/1N4003_DO-41.part.json")),
    ("1N4004_DO-41", include_str!("../examples/1N4004_DO-41.part.json")),
    ("1N4005_DO-41", include_str!("../examples/1N4005_DO-41.part.json")),
    ("1N4006_DO-41", include_str!("../examples/1N4006_DO-41.part.json")),
    ("DB107_DIP-4", include_str!("../examples/DB107_DIP-4.part.json")),
    ("1N4728A_DO-41", include_str!("../examples/1N4728A_DO-41.part.json")),
    ("1N5817_DO-41", include_str!("../examples/1N5817_DO-41.part.json")),
    ("74HC595_SOIC-16", include_str!("../examples/74HC595_SOIC-16.part.json")),
    ("74HC595_DIP-16", include_str!("../examples/74HC595_DIP-16.part.json")),
    ("74HC163_DIP-16", include_str!("../examples/74HC163_DIP-16.part.json")),
    ("74HC163_SOIC-16", include_str!("../examples/74HC163_SOIC-16.part.json")),
    ("74HC393_DIP-14", include_str!("../examples/74HC393_DIP-14.part.json")),
    ("74HC393_SOIC-14", include_str!("../examples/74HC393_SOIC-14.part.json")),
    ("74HC139_DIP-16", include_str!("../examples/74HC139_DIP-16.part.json")),
    ("74HC139_SOIC-16", include_str!("../examples/74HC139_SOIC-16.part.json")),
    ("74HC153_DIP-16", include_str!("../examples/74HC153_DIP-16.part.json")),
    ("74HC153_SOIC-16", include_str!("../examples/74HC153_SOIC-16.part.json")),
    ("74HC157_DIP-16", include_str!("../examples/74HC157_DIP-16.part.json")),
    ("74HC157_SOIC-16", include_str!("../examples/74HC157_SOIC-16.part.json")),
    ("74HC164_DIP-14", include_str!("../examples/74HC164_DIP-14.part.json")),
    ("74HC164_SOIC-14", include_str!("../examples/74HC164_SOIC-14.part.json")),
    ("74HC165_DIP-16", include_str!("../examples/74HC165_DIP-16.part.json")),
    ("74HC165_SOIC-16", include_str!("../examples/74HC165_SOIC-16.part.json")),
    ("74HC283_DIP-16", include_str!("../examples/74HC283_DIP-16.part.json")),
    ("74HC283_SOIC-16", include_str!("../examples/74HC283_SOIC-16.part.json")),
    ("74HC4040_DIP-16", include_str!("../examples/74HC4040_DIP-16.part.json")),
    ("ROM32x8_DIP-16", include_str!("../examples/ROM32x8_DIP-16.part.json")),
    ("ADC4_FLASH_DIP-8", include_str!("../examples/ADC4_FLASH_DIP-8.part.json")),
    ("ADC4_SAR_DIP-10", include_str!("../examples/ADC4_SAR_DIP-10.part.json")),
    ("74HC4040_SOIC-16", include_str!("../examples/74HC4040_SOIC-16.part.json")),
    ("CD4011B_DIP-14", include_str!("../examples/CD4011B_DIP-14.part.json")),
    ("CD4011B_SOIC-14", include_str!("../examples/CD4011B_SOIC-14.part.json")),
    ("CD4093B_DIP-14", include_str!("../examples/CD4093B_DIP-14.part.json")),
    ("CD4093B_SOIC-14", include_str!("../examples/CD4093B_SOIC-14.part.json")),
    ("CD4069UB_DIP-14", include_str!("../examples/CD4069UB_DIP-14.part.json")),
    ("CD4069UB_SOIC-14", include_str!("../examples/CD4069UB_SOIC-14.part.json")),
    ("CD4013B_DIP-14", include_str!("../examples/CD4013B_DIP-14.part.json")),
    ("CD4013B_SOIC-14", include_str!("../examples/CD4013B_SOIC-14.part.json")),
    ("CD4017B_DIP-16", include_str!("../examples/CD4017B_DIP-16.part.json")),
    ("CD4017B_SOIC-16", include_str!("../examples/CD4017B_SOIC-16.part.json")),
    ("CD4060B_DIP-16", include_str!("../examples/CD4060B_DIP-16.part.json")),
    ("CD4060B_SOIC-16", include_str!("../examples/CD4060B_SOIC-16.part.json")),
    ("CD4066B_DIP-14", include_str!("../examples/CD4066B_DIP-14.part.json")),
    ("CD4066B_SOIC-14", include_str!("../examples/CD4066B_SOIC-14.part.json")),
    ("LMC555_DIP-8", include_str!("../examples/LMC555_DIP-8.part.json")),
    ("LMC555_SOIC-8", include_str!("../examples/LMC555_SOIC-8.part.json")),
    ("LM311_DIP-8", include_str!("../examples/LM311_DIP-8.part.json")),
    ("LM311_SOIC-8", include_str!("../examples/LM311_SOIC-8.part.json")),
    ("TL494_DIP-16", include_str!("../examples/TL494_DIP-16.part.json")),
    ("TL494_SOIC-16", include_str!("../examples/TL494_SOIC-16.part.json")),
    ("UA741_DIP-8", include_str!("../examples/UA741_DIP-8.part.json")),
    ("UA741_SOIC-8", include_str!("../examples/UA741_SOIC-8.part.json")),
    ("LM358P_DIP-8", include_str!("../examples/LM358P_DIP-8.part.json")),
    ("LM324N_DIP-14", include_str!("../examples/LM324N_DIP-14.part.json")),
    ("TL071CP_DIP-8", include_str!("../examples/TL071CP_DIP-8.part.json")),
    ("TL072CP_DIP-8", include_str!("../examples/TL072CP_DIP-8.part.json")),
    ("TL074CN_DIP-14", include_str!("../examples/TL074CN_DIP-14.part.json")),
    ("NE5532P_DIP-8", include_str!("../examples/NE5532P_DIP-8.part.json")),
    ("LM339N_DIP-14", include_str!("../examples/LM339N_DIP-14.part.json")),
    ("LM393P_DIP-8", include_str!("../examples/LM393P_DIP-8.part.json")),
    ("TPS54331D_SOIC-8", include_str!("../examples/TPS54331D_SOIC-8.part.json")),
    ("TPS5430DDA_SOIC-8EP", include_str!("../examples/TPS5430DDA_SOIC-8EP.part.json")),
    ("TPS563201DDC_SOT-23-6", include_str!("../examples/TPS563201DDC_SOT-23-6.part.json")),
    ("AP63200WU_TSOT-26", include_str!("../examples/AP63200WU_TSOT-26.part.json")),
    ("AP63203WU_TSOT-26", include_str!("../examples/AP63203WU_TSOT-26.part.json")),
    ("AP63205WU_TSOT-26", include_str!("../examples/AP63205WU_TSOT-26.part.json")),
    ("LM2577T-ADJ_TO-220-5", include_str!("../examples/LM2577T-ADJ_TO-220-5.part.json")),
    ("LM2577S-ADJ_TO-263-5", include_str!("../examples/LM2577S-ADJ_TO-263-5.part.json")),
    ("SA56-11SRWA", include_str!("../examples/SA56-11SRWA.part.json")),
    ("CA56-12SRWA", include_str!("../examples/CA56-12SRWA.part.json")),
    ("CC56-12SRWA", include_str!("../examples/CC56-12SRWA.part.json")),
    ("28BYJ-48", include_str!("../examples/28BYJ-48.part.json")),
    ("MCP4725A0T-E-CH_SOT-23-6", include_str!("../examples/MCP4725A0T-E-CH_SOT-23-6.part.json")),
    ("ADS1115IDGSR_VSSOP-10", include_str!("../examples/ADS1115IDGSR_VSSOP-10.part.json")),
    ("MCP23017-E-SP_DIP-28", include_str!("../examples/MCP23017-E-SP_DIP-28.part.json")),
    ("MCP23017-E-SO_SOIC-28W", include_str!("../examples/MCP23017-E-SO_SOIC-28W.part.json")),
    ("DS1307_DIP-8", include_str!("../examples/DS1307_DIP-8.part.json")),
    ("DS1307Z_SOIC-8", include_str!("../examples/DS1307Z_SOIC-8.part.json")),
    ("DS3231SN_SOIC-16W", include_str!("../examples/DS3231SN_SOIC-16W.part.json")),
    ("INA226AIDGSR_VSSOP-10", include_str!("../examples/INA226AIDGSR_VSSOP-10.part.json")),
    ("LM75BIM-5_SOIC-8", include_str!("../examples/LM75BIM-5_SOIC-8.part.json")),
    ("BH1750FVI-TR_WSOF6I", include_str!("../examples/BH1750FVI-TR_WSOF6I.part.json")),
    ("BME280_LGA-8", include_str!("../examples/BME280_LGA-8.part.json")),
    ("PCA9685PW_TSSOP-28", include_str!("../examples/PCA9685PW_TSSOP-28.part.json")),
    ("ESP32-WROOM-32E", include_str!("../examples/ESP32-WROOM-32E.part.json")),
    ("MCP2515-I-P_DIP-18", include_str!("../examples/MCP2515-I-P_DIP-18.part.json")),
    ("MCP2515-I-SO_SOIC-18W", include_str!("../examples/MCP2515-I-SO_SOIC-18W.part.json")),
    ("TCA9548APWR_TSSOP-24", include_str!("../examples/TCA9548APWR_TSSOP-24.part.json")),
    ("HX711_SOP-16", include_str!("../examples/HX711_SOP-16.part.json")),
    ("WS2812B", include_str!("../examples/WS2812B.part.json")),
    ("HC-SR04", include_str!("../examples/HC-SR04.part.json")),
    ("DHT22", include_str!("../examples/DHT22.part.json")),
    ("PIC12F629-I-P_DIP-8", include_str!("../examples/PIC12F629-I-P_DIP-8.part.json")),
    ("PIC12F675-I-P_DIP-8", include_str!("../examples/PIC12F675-I-P_DIP-8.part.json")),
    ("MCP3008-I-P_DIP-16", include_str!("../examples/MCP3008-I-P_DIP-16.part.json")),
    ("MCP3008-I-SL_SOIC-16", include_str!("../examples/MCP3008-I-SL_SOIC-16.part.json")),
    ("DS18B20_TO-92", include_str!("../examples/DS18B20_TO-92.part.json")),
    ("MAX7219CNG_DIP-24", include_str!("../examples/MAX7219CNG_DIP-24.part.json")),
    ("MAX7219CWG_SOIC-24W", include_str!("../examples/MAX7219CWG_SOIC-24W.part.json")),
    ("DRV8825PWP_HTSSOP-28", include_str!("../examples/DRV8825PWP_HTSSOP-28.part.json")),
    ("A4988SETTR-T_QFN-28", include_str!("../examples/A4988SETTR-T_QFN-28.part.json")),
    ("TL081CP_DIP-8", include_str!("../examples/TL081CP_DIP-8.part.json")),
    ("TL082CP_DIP-8", include_str!("../examples/TL082CP_DIP-8.part.json")),
    ("TL084CN_DIP-14", include_str!("../examples/TL084CN_DIP-14.part.json")),
    ("LM833N_DIP-8", include_str!("../examples/LM833N_DIP-8.part.json")),
    ("OPA2134PA_DIP-8", include_str!("../examples/OPA2134PA_DIP-8.part.json")),
    ("LM833M_SOIC-8", include_str!("../examples/LM833M_SOIC-8.part.json")),
    ("OPA2134UA_SOIC-8", include_str!("../examples/OPA2134UA_SOIC-8.part.json")),
    ("LM1875T_TO-220-5", include_str!("../examples/LM1875T_TO-220-5.part.json")),
    ("INA128P_DIP-8", include_str!("../examples/INA128P_DIP-8.part.json")),
    ("INA128U_SOIC-8", include_str!("../examples/INA128U_SOIC-8.part.json")),
    ("MCP41010-I-P_DIP-8", include_str!("../examples/MCP41010-I-P_DIP-8.part.json")),
    ("MCP41010-I-SN_SOIC-8", include_str!("../examples/MCP41010-I-SN_SOIC-8.part.json")),
    ("MCP41050-I-P_DIP-8", include_str!("../examples/MCP41050-I-P_DIP-8.part.json")),
    ("MCP41050-I-SN_SOIC-8", include_str!("../examples/MCP41050-I-SN_SOIC-8.part.json")),
    ("MCP41100-I-P_DIP-8", include_str!("../examples/MCP41100-I-P_DIP-8.part.json")),
    ("MCP41100-I-SN_SOIC-8", include_str!("../examples/MCP41100-I-SN_SOIC-8.part.json")),
    ("TXS0108EPW_TSSOP-20", include_str!("../examples/TXS0108EPW_TSSOP-20.part.json")),
    ("SN74AHCT125N_DIP-14", include_str!("../examples/SN74AHCT125N_DIP-14.part.json")),
    ("SN74AHCT125D_SOIC-14", include_str!("../examples/SN74AHCT125D_SOIC-14.part.json")),
    ("SN74LVC8T245PW_TSSOP-24", include_str!("../examples/SN74LVC8T245PW_TSSOP-24.part.json")),
    ("ADS1015IDGSR_VSSOP-10", include_str!("../examples/ADS1015IDGSR_VSSOP-10.part.json")),
    ("TMP117AIDRVR_WSON-6", include_str!("../examples/TMP117AIDRVR_WSON-6.part.json")),
    ("MCP9808T-E-MS_MSOP-8", include_str!("../examples/MCP9808T-E-MS_MSOP-8.part.json")),
    ("MCP23008-E-P_DIP-18", include_str!("../examples/MCP23008-E-P_DIP-18.part.json")),
    ("MCP23008-E-SO_SOIC-18W", include_str!("../examples/MCP23008-E-SO_SOIC-18W.part.json")),
    ("BMP280_LGA-8", include_str!("../examples/BMP280_LGA-8.part.json")),
    ("VEML7700-TR_SMD-4", include_str!("../examples/VEML7700-TR_SMD-4.part.json")),
    ("MCP3202-CI-P_DIP-8", include_str!("../examples/MCP3202-CI-P_DIP-8.part.json")),
    ("MCP4131-103E-P_DIP-8", include_str!("../examples/MCP4131-103E-P_DIP-8.part.json")),
    ("MCP3202-CI-SN_SOIC-8", include_str!("../examples/MCP3202-CI-SN_SOIC-8.part.json")),
    ("MCP4131-103E-SN_SOIC-8", include_str!("../examples/MCP4131-103E-SN_SOIC-8.part.json")),
    ("LT1013CP_DIP-8", include_str!("../examples/LT1013CP_DIP-8.part.json")),
    ("TLV2372IP_DIP-8", include_str!("../examples/TLV2372IP_DIP-8.part.json")),
    ("TLV2372IDR_SOIC-8", include_str!("../examples/TLV2372IDR_SOIC-8.part.json")),
    ("OPA2340UA_SOIC-8", include_str!("../examples/OPA2340UA_SOIC-8.part.json")),
    ("MCP602-I-P_DIP-8", include_str!("../examples/MCP602-I-P_DIP-8.part.json")),
    ("MCP602-I-SN_SOIC-8", include_str!("../examples/MCP602-I-SN_SOIC-8.part.json")),
    ("MCP6022-I-P_DIP-8", include_str!("../examples/MCP6022-I-P_DIP-8.part.json")),
    ("MCP6022-I-SN_SOIC-8", include_str!("../examples/MCP6022-I-SN_SOIC-8.part.json")),
    ("LM336Z-2.5_TO-92", include_str!("../examples/LM336Z-2.5_TO-92.part.json")),
    ("LM385Z-2.5_TO-92", include_str!("../examples/LM385Z-2.5_TO-92.part.json")),
    ("TL431CLP_TO-92", include_str!("../examples/TL431CLP_TO-92.part.json")),
    ("LM338T_TO-220", include_str!("../examples/LM338T_TO-220.part.json")),
    ("LM1084IT-ADJ_TO-220", include_str!("../examples/LM1084IT-ADJ_TO-220.part.json")),
    ("LM1084IT-3.3_TO-220", include_str!("../examples/LM1084IT-3.3_TO-220.part.json")),
    ("LM1084IT-5.0_TO-220", include_str!("../examples/LM1084IT-5.0_TO-220.part.json")),
    ("LM2931AZ-5.0_TO-92", include_str!("../examples/LM2931AZ-5.0_TO-92.part.json")),
    ("LM723CN_DIP-14", include_str!("../examples/LM723CN_DIP-14.part.json")),
    ("INA333AIDGKR_VSSOP-8", include_str!("../examples/INA333AIDGKR_VSSOP-8.part.json")),
    ("LM13700N_DIP-16", include_str!("../examples/LM13700N_DIP-16.part.json")),
    ("LM13700M_SOIC-16", include_str!("../examples/LM13700M_SOIC-16.part.json")),
    ("LM331N_DIP-8", include_str!("../examples/LM331N_DIP-8.part.json")),
    ("LM4871N_DIP-8", include_str!("../examples/LM4871N_DIP-8.part.json")),
    ("LM4871MX_SOIC-8", include_str!("../examples/LM4871MX_SOIC-8.part.json")),
    ("UC3843N_DIP-8", include_str!("../examples/UC3843N_DIP-8.part.json")),
    ("UC3843D8_SOIC-8", include_str!("../examples/UC3843D8_SOIC-8.part.json")),
    ("UC3842N_DIP-8", include_str!("../examples/UC3842N_DIP-8.part.json")),
    ("UC3842D8_SOIC-8", include_str!("../examples/UC3842D8_SOIC-8.part.json")),
    ("UC3525AN_DIP-16", include_str!("../examples/UC3525AN_DIP-16.part.json")),
    ("TPS61040DBVR_SOT-23-5", include_str!("../examples/TPS61040DBVR_SOT-23-5.part.json")),
    ("DRV8871DDAR_SOIC-8EP", include_str!("../examples/DRV8871DDAR_SOIC-8EP.part.json")),
    ("TPS2553DBVR_SOT-23-6", include_str!("../examples/TPS2553DBVR_SOT-23-6.part.json")),
    ("6N138M_DIP-8", include_str!("../examples/6N138M_DIP-8.part.json")),
    ("6N139M_DIP-8", include_str!("../examples/6N139M_DIP-8.part.json")),
    ("74HC30_DIP-14", include_str!("../examples/74HC30_DIP-14.part.json")),
    ("74HC30_SOIC-14", include_str!("../examples/74HC30_SOIC-14.part.json")),
    ("74HC85_DIP-16", include_str!("../examples/74HC85_DIP-16.part.json")),
    ("74HC85_SOIC-16", include_str!("../examples/74HC85_SOIC-16.part.json")),
    ("74HC147_DIP-16", include_str!("../examples/74HC147_DIP-16.part.json")),
    ("74HC147_SOIC-16", include_str!("../examples/74HC147_SOIC-16.part.json")),
    ("74HC123_DIP-16", include_str!("../examples/74HC123_DIP-16.part.json")),
    ("74HC123_SOIC-16", include_str!("../examples/74HC123_SOIC-16.part.json")),
    ("CD14538B_DIP-16", include_str!("../examples/CD14538B_DIP-16.part.json")),
    ("CD14538B_SOIC-16", include_str!("../examples/CD14538B_SOIC-16.part.json")),
    ("CD4029B_DIP-16", include_str!("../examples/CD4029B_DIP-16.part.json")),
    ("CD4029B_SOIC-16", include_str!("../examples/CD4029B_SOIC-16.part.json")),
    ("SN74LVC1G14DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G14DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G08DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G08DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G00DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G00DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G02DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G02DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G04DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G04DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G07DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G07DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G17DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G17DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G32DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G32DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G79DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G79DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G86DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G86DBVR_SOT-23-5.part.json")),
    ("SN74LVC1G125DBVR_SOT-23-5", include_str!("../examples/SN74LVC1G125DBVR_SOT-23-5.part.json")),
    ("SN74LVC245AN_DIP-20", include_str!("../examples/SN74LVC245AN_DIP-20.part.json")),
    ("SN74LVC245ADW_SOIC-20W", include_str!("../examples/SN74LVC245ADW_SOIC-20W.part.json")),
    ("ISO7721DR_SOIC-8", include_str!("../examples/ISO7721DR_SOIC-8.part.json")),
    ("MCP2551-I-P_DIP-8", include_str!("../examples/MCP2551-I-P_DIP-8.part.json")),
    ("MCP2551-I-SN_SOIC-8", include_str!("../examples/MCP2551-I-SN_SOIC-8.part.json")),
    ("ISO1050DWR_SOIC-16W", include_str!("../examples/ISO1050DWR_SOIC-16W.part.json")),
    ("XL1509-ADJE1_SOP-8", include_str!("../examples/XL1509-ADJE1_SOP-8.part.json")),
    ("XL1509-3.3E1_SOP-8", include_str!("../examples/XL1509-3.3E1_SOP-8.part.json")),
    ("XL1509-5.0E1_SOP-8", include_str!("../examples/XL1509-5.0E1_SOP-8.part.json")),
    ("XL1509-12E1_SOP-8", include_str!("../examples/XL1509-12E1_SOP-8.part.json")),
    ("TCRT5000", include_str!("../examples/TCRT5000.part.json")),
    ("TSOP38238", include_str!("../examples/TSOP38238.part.json")),
    ("TSOP38438", include_str!("../examples/TSOP38438.part.json")),
    ("100SP1T1B1M2QE", include_str!("../examples/100SP1T1B1M2QE.part.json")),
    ("100DP1T1B1M2QE", include_str!("../examples/100DP1T1B1M2QE.part.json")),
    ("AS6C62256-55PCN_DIP-28", include_str!("../examples/AS6C62256-55PCN_DIP-28.part.json")),
    ("AT28C256-15PU_DIP-28", include_str!("../examples/AT28C256-15PU_DIP-28.part.json")),
    ("24LC256-I-P_DIP-8", include_str!("../examples/24LC256-I-P_DIP-8.part.json")),
    ("24LC02B-I-P_DIP-8", include_str!("../examples/24LC02B-I-P_DIP-8.part.json")),
    ("24LC02B-I-SN_SOIC-8", include_str!("../examples/24LC02B-I-SN_SOIC-8.part.json")),
    ("25LC256-I-P_DIP-8", include_str!("../examples/25LC256-I-P_DIP-8.part.json")),
    ("23LC1024-I-P_DIP-8", include_str!("../examples/23LC1024-I-P_DIP-8.part.json")),
    ("25LC256-I-SN_SOIC-8", include_str!("../examples/25LC256-I-SN_SOIC-8.part.json")),
    ("23LC1024-I-SN_SOIC-8", include_str!("../examples/23LC1024-I-SN_SOIC-8.part.json")),
    ("ATMEGA328P-PU_DIP-28", include_str!("../examples/ATMEGA328P-PU_DIP-28.part.json")),
    ("PIC12F683-I-P_DIP-8", include_str!("../examples/PIC12F683-I-P_DIP-8.part.json")),
    ("PIC12F1822-I-P_DIP-8", include_str!("../examples/PIC12F1822-I-P_DIP-8.part.json")),
    ("PIC16F1827-I-P_DIP-18", include_str!("../examples/PIC16F1827-I-P_DIP-18.part.json")),
    ("ATF22V10C-15PU_DIP-24", include_str!("../examples/ATF22V10C-15PU_DIP-24.part.json")),
    ("CD4511B_DIP-16", include_str!("../examples/CD4511B_DIP-16.part.json")),
    ("CD4511B_SOIC-16", include_str!("../examples/CD4511B_SOIC-16.part.json")),
    ("74HC244_DIP-20", include_str!("../examples/74HC244_DIP-20.part.json")),
    ("74HC244_SOIC-20W", include_str!("../examples/74HC244_SOIC-20W.part.json")),
    ("74HC245_DIP-20", include_str!("../examples/74HC245_DIP-20.part.json")),
    ("74HC245_SOIC-20W", include_str!("../examples/74HC245_SOIC-20W.part.json")),
    ("74HC373_DIP-20", include_str!("../examples/74HC373_DIP-20.part.json")),
    ("74HC373_SOIC-20W", include_str!("../examples/74HC373_SOIC-20W.part.json")),
    ("74HC574_DIP-20", include_str!("../examples/74HC574_DIP-20.part.json")),
    ("74HC574_SOIC-20W", include_str!("../examples/74HC574_SOIC-20W.part.json")),
    ("MCP3204-CI-P_DIP-14", include_str!("../examples/MCP3204-CI-P_DIP-14.part.json")),
    ("MCP3204-CI-SL_SOIC-14", include_str!("../examples/MCP3204-CI-SL_SOIC-14.part.json")),
    ("MCP3208-CI-P_DIP-16", include_str!("../examples/MCP3208-CI-P_DIP-16.part.json")),
    ("MCP3208-CI-SL_SOIC-16", include_str!("../examples/MCP3208-CI-SL_SOIC-16.part.json")),
    ("MCP4921-E-P_DIP-8", include_str!("../examples/MCP4921-E-P_DIP-8.part.json")),
    ("MCP4921-E-SN_SOIC-8", include_str!("../examples/MCP4921-E-SN_SOIC-8.part.json")),
    ("MCP4922-E-P_DIP-14", include_str!("../examples/MCP4922-E-P_DIP-14.part.json")),
    ("MCP4922-E-SL_SOIC-14", include_str!("../examples/MCP4922-E-SL_SOIC-14.part.json")),
    ("MCP3421A0T-E-CH_SOT-23-6", include_str!("../examples/MCP3421A0T-E-CH_SOT-23-6.part.json")),
    ("TMP102AIDRLR_SOT563", include_str!("../examples/TMP102AIDRLR_SOT563.part.json")),
    ("LMV358IDR_SOIC-8", include_str!("../examples/LMV358IDR_SOIC-8.part.json")),
    ("LMV321IDBVR_SOT-23-5", include_str!("../examples/LMV321IDBVR_SOT-23-5.part.json")),
    ("TLC272CP_DIP-8", include_str!("../examples/TLC272CP_DIP-8.part.json")),
    ("TLC272CDR_SOIC-8", include_str!("../examples/TLC272CDR_SOIC-8.part.json")),
    ("LF353P_DIP-8", include_str!("../examples/LF353P_DIP-8.part.json")),
    ("LF353DR_SOIC-8", include_str!("../examples/LF353DR_SOIC-8.part.json")),
    ("LF356N_DIP-8", include_str!("../examples/LF356N_DIP-8.part.json")),
    ("LF356M_SOIC-8", include_str!("../examples/LF356M_SOIC-8.part.json")),
    ("NE5534P_DIP-8", include_str!("../examples/NE5534P_DIP-8.part.json")),
    ("NE5534DR_SOIC-8", include_str!("../examples/NE5534DR_SOIC-8.part.json")),
    ("LM2940T-5.0_TO-220", include_str!("../examples/LM2940T-5.0_TO-220.part.json")),
    ("LM2940T-12.0_TO-220", include_str!("../examples/LM2940T-12.0_TO-220.part.json")),
    ("LP2950CZ-5.0_TO-92", include_str!("../examples/LP2950CZ-5.0_TO-92.part.json")),
    ("LP2950CZ-3.3_TO-92", include_str!("../examples/LP2950CZ-3.3_TO-92.part.json")),
    ("MCP1702-3302E-TO_TO-92", include_str!("../examples/MCP1702-3302E-TO_TO-92.part.json")),
    ("MCP1702-5002E-TO_TO-92", include_str!("../examples/MCP1702-5002E-TO_TO-92.part.json")),
    ("LM335Z_TO-92", include_str!("../examples/LM335Z_TO-92.part.json")),
    ("MCP9700-E-TO_TO-92", include_str!("../examples/MCP9700-E-TO_TO-92.part.json")),
    ("MCP9700T-E-TT_SOT-23", include_str!("../examples/MCP9700T-E-TT_SOT-23.part.json")),
    ("SN754410NE_DIP-16", include_str!("../examples/SN754410NE_DIP-16.part.json")),
    ("TPIC6B595N_DIP-20", include_str!("../examples/TPIC6B595N_DIP-20.part.json")),
    ("TPIC6B595DW_SOIC-20W", include_str!("../examples/TPIC6B595DW_SOIC-20W.part.json")),
    ("LM3914N-1_DIP-18", include_str!("../examples/LM3914N-1_DIP-18.part.json")),
    ("MAX232N_DIP-16", include_str!("../examples/MAX232N_DIP-16.part.json")),
    ("MAX232DR_SOIC-16", include_str!("../examples/MAX232DR_SOIC-16.part.json")),
    ("NE556N_DIP-14", include_str!("../examples/NE556N_DIP-14.part.json")),
    ("NE556DR_SOIC-14", include_str!("../examples/NE556DR_SOIC-14.part.json")),
    ("6N137M_DIP-8", include_str!("../examples/6N137M_DIP-8.part.json")),
    ("H11L1M_DIP-6", include_str!("../examples/H11L1M_DIP-6.part.json")),
    ("74HC10_DIP-14", include_str!("../examples/74HC10_DIP-14.part.json")),
    ("74HC10_SOIC-14", include_str!("../examples/74HC10_SOIC-14.part.json")),
    ("74HC20_DIP-14", include_str!("../examples/74HC20_DIP-14.part.json")),
    ("74HC20_SOIC-14", include_str!("../examples/74HC20_SOIC-14.part.json")),
    ("74HC27_DIP-14", include_str!("../examples/74HC27_DIP-14.part.json")),
    ("74HC27_SOIC-14", include_str!("../examples/74HC27_SOIC-14.part.json")),
    ("74HC132_DIP-14", include_str!("../examples/74HC132_DIP-14.part.json")),
    ("74HC132_SOIC-14", include_str!("../examples/74HC132_SOIC-14.part.json")),
    ("CD4001B_DIP-14", include_str!("../examples/CD4001B_DIP-14.part.json")),
    ("CD4001B_SOIC-14", include_str!("../examples/CD4001B_SOIC-14.part.json")),
    ("CD4071B_DIP-14", include_str!("../examples/CD4071B_DIP-14.part.json")),
    ("CD4071B_SOIC-14", include_str!("../examples/CD4071B_SOIC-14.part.json")),
    ("CD4081B_DIP-14", include_str!("../examples/CD4081B_DIP-14.part.json")),
    ("CD4081B_SOIC-14", include_str!("../examples/CD4081B_SOIC-14.part.json")),
    ("CD4070B_DIP-14", include_str!("../examples/CD4070B_DIP-14.part.json")),
    ("CD4070B_SOIC-14", include_str!("../examples/CD4070B_SOIC-14.part.json")),
    ("74HC112_DIP-16", include_str!("../examples/74HC112_DIP-16.part.json")),
    ("74HC112_SOIC-16", include_str!("../examples/74HC112_SOIC-16.part.json")),
    ("74HC175_DIP-16", include_str!("../examples/74HC175_DIP-16.part.json")),
    ("74HC175_SOIC-16", include_str!("../examples/74HC175_SOIC-16.part.json")),
    ("74HC273_DIP-20", include_str!("../examples/74HC273_DIP-20.part.json")),
    ("74HC273_SOIC-20W", include_str!("../examples/74HC273_SOIC-20W.part.json")),
    ("74HC541_DIP-20", include_str!("../examples/74HC541_DIP-20.part.json")),
    ("74HC541_SOIC-20W", include_str!("../examples/74HC541_SOIC-20W.part.json")),
    ("74HC193_DIP-16", include_str!("../examples/74HC193_DIP-16.part.json")),
    ("74HC193_SOIC-16", include_str!("../examples/74HC193_SOIC-16.part.json")),
    ("74HC4051_DIP-16", include_str!("../examples/74HC4051_DIP-16.part.json")),
    ("74HC4051_SOIC-16", include_str!("../examples/74HC4051_SOIC-16.part.json")),
    ("74HC4066_SOIC-14", include_str!("../examples/74HC4066_SOIC-14.part.json")),
    ("CD4094B_DIP-16", include_str!("../examples/CD4094B_DIP-16.part.json")),
    ("CD4026B_DIP-16", include_str!("../examples/CD4026B_DIP-16.part.json")),
    ("CD4020B_DIP-16", include_str!("../examples/CD4020B_DIP-16.part.json")),
    ("CD4518B_DIP-16", include_str!("../examples/CD4518B_DIP-16.part.json")),
    ("CD4518B_SOIC-16", include_str!("../examples/CD4518B_SOIC-16.part.json")),
    ("CD4520B_DIP-16", include_str!("../examples/CD4520B_DIP-16.part.json")),
    ("CD4520B_SOIC-16", include_str!("../examples/CD4520B_SOIC-16.part.json")),
    ("74HC125_DIP-14", include_str!("../examples/74HC125_DIP-14.part.json")),
    ("74HC125_SOIC-14", include_str!("../examples/74HC125_SOIC-14.part.json")),
    ("74HC126_DIP-14", include_str!("../examples/74HC126_DIP-14.part.json")),
    ("74HC126_SOIC-14", include_str!("../examples/74HC126_SOIC-14.part.json")),
    ("74HC4017_DIP-16", include_str!("../examples/74HC4017_DIP-16.part.json")),
    ("74HC161_DIP-16", include_str!("../examples/74HC161_DIP-16.part.json")),
    ("74HC161_SOIC-16", include_str!("../examples/74HC161_SOIC-16.part.json")),
    ("74HC138_DIP-16", include_str!("../examples/74HC138_DIP-16.part.json")),
    ("74HC138_SOIC-16", include_str!("../examples/74HC138_SOIC-16.part.json")),
    ("74HC151_DIP-16", include_str!("../examples/74HC151_DIP-16.part.json")),
    ("74HC151_SOIC-16", include_str!("../examples/74HC151_SOIC-16.part.json")),
    ("AMS1117-5.0_SOT-223", include_str!("../examples/AMS1117-5.0_SOT-223.part.json")),
    ("ATtiny85_SOIC-8", include_str!("../examples/ATtiny85_SOIC-8.part.json")),
    ("BSS138_SOT-23", include_str!("../examples/BSS138_SOT-23.part.json")),
    ("NDT3055L_SOT-223", include_str!("../examples/NDT3055L_SOT-223.part.json")),
    ("NDS7002A_SOT-23", include_str!("../examples/NDS7002A_SOT-23.part.json")),
    ("SW_SAMPLE_DEMO", include_str!("../examples/SW_SAMPLE_DEMO.part.json")),
    ("SW_PUSH", include_str!("../examples/SW_PUSH.part.json")),
    ("B3F-1000", include_str!("../examples/B3F-1000.part.json")),
    ("SW_SLIDE", include_str!("../examples/SW_SLIDE.part.json")),
    ("MFS201N-4-Z", include_str!("../examples/MFS201N-4-Z.part.json")),
    ("MFS201N-9-Z", include_str!("../examples/MFS201N-9-Z.part.json")),
    ("MFS201N-16-Z", include_str!("../examples/MFS201N-16-Z.part.json")),
    ("MFS201N-19-Z", include_str!("../examples/MFS201N-19-Z.part.json")),
    ("MFS201N-20-Z", include_str!("../examples/MFS201N-20-Z.part.json")),
    ("MFS201N-21-Z", include_str!("../examples/MFS201N-21-Z.part.json")),
    ("MFS201N-23-Z", include_str!("../examples/MFS201N-23-Z.part.json")),
    ("MFS201N-24-Z", include_str!("../examples/MFS201N-24-Z.part.json")),
    ("MFS101D-6-Z", include_str!("../examples/MFS101D-6-Z.part.json")),
    ("MFS101D-8-Z", include_str!("../examples/MFS101D-8-Z.part.json")),
    ("MFS101D-9-Z", include_str!("../examples/MFS101D-9-Z.part.json")),
    ("MFS101D-10-Z", include_str!("../examples/MFS101D-10-Z.part.json")),
    ("MFS401N-2-Z", include_str!("../examples/MFS401N-2-Z.part.json")),
    ("TYPE-C-31-M-12", include_str!("../examples/TYPE-C-31-M-12.part.json")),
    ("USB4085-GF-A", include_str!("../examples/USB4085-GF-A.part.json")),
    ("USB4105-GF-A", include_str!("../examples/USB4105-GF-A.part.json")),
    ("USB4110-GF-A", include_str!("../examples/USB4110-GF-A.part.json")),
    ("USB4115-03-C", include_str!("../examples/USB4115-03-C.part.json")),
    ("USB4125-GF-A", include_str!("../examples/USB4125-GF-A.part.json")),
    ("USB4135-GF-A", include_str!("../examples/USB4135-GF-A.part.json")),
    ("IRLZ44N_TO-220", include_str!("../examples/IRLZ44N_TO-220.part.json")),
    ("LM317_TO-220", include_str!("../examples/LM317_TO-220.part.json")),
    ("LM317L_TO-92", include_str!("../examples/LM317L_TO-92.part.json")),
    ("LM324_SOIC-14", include_str!("../examples/LM324_SOIC-14.part.json")),
    ("LM339_SOIC-14", include_str!("../examples/LM339_SOIC-14.part.json")),
    ("LM139_SOIC-14", include_str!("../examples/LM139_SOIC-14.part.json")),
    ("LM393_SOIC-8", include_str!("../examples/LM393_SOIC-8.part.json")),
    ("LM393B_SOIC-8", include_str!("../examples/LM393B_SOIC-8.part.json")),
    ("LM2903B_SOIC-8", include_str!("../examples/LM2903B_SOIC-8.part.json")),
    ("ULN2803A_DIP-18", include_str!("../examples/ULN2803A_DIP-18.part.json")),
    ("LM7812_TO-220", include_str!("../examples/LM7812_TO-220.part.json")),
    ("MCP1700-3302_SOT-23", include_str!("../examples/MCP1700-3302_SOT-23.part.json")),
    ("HT7333-A_SOT-89", include_str!("../examples/HT7333-A_SOT-89.part.json")),
    ("HT7318-A_SOT-89", include_str!("../examples/HT7318-A_SOT-89.part.json")),
    ("HT7325-A_SOT-89", include_str!("../examples/HT7325-A_SOT-89.part.json")),
    ("HT7327-A_SOT-89", include_str!("../examples/HT7327-A_SOT-89.part.json")),
    ("HT7330-A_SOT-89", include_str!("../examples/HT7330-A_SOT-89.part.json")),
    ("HT7335-A_SOT-89", include_str!("../examples/HT7335-A_SOT-89.part.json")),
    ("HT7341-A_SOT-89", include_str!("../examples/HT7341-A_SOT-89.part.json")),
    ("HT7350-A_SOT-89", include_str!("../examples/HT7350-A_SOT-89.part.json")),
    ("LM2596S-ADJ_TO-263-5", include_str!("../examples/LM2596S-ADJ_TO-263-5.part.json")),
    ("LM2596S-3.3_TO-263-5", include_str!("../examples/LM2596S-3.3_TO-263-5.part.json")),
    ("LM2596S-5.0_TO-263-5", include_str!("../examples/LM2596S-5.0_TO-263-5.part.json")),
    ("LM2596S-12_TO-263-5", include_str!("../examples/LM2596S-12_TO-263-5.part.json")),
    ("LM2576TV-ADJ_TO-220-5", include_str!("../examples/LM2576TV-ADJ_TO-220-5.part.json")),
    ("LM2576TV-5_TO-220-5", include_str!("../examples/LM2576TV-5_TO-220-5.part.json")),
    ("LM2576D2T-ADJ_TO-263-5", include_str!("../examples/LM2576D2T-ADJ_TO-263-5.part.json")),
    ("LM2576D2T-5_TO-263-5", include_str!("../examples/LM2576D2T-5_TO-263-5.part.json")),
    ("LM2576D2T-12_TO-263-5", include_str!("../examples/LM2576D2T-12_TO-263-5.part.json")),
    ("LM2576D2T-15_TO-263-5", include_str!("../examples/LM2576D2T-15_TO-263-5.part.json")),
    ("LTV-827_DIP-8", include_str!("../examples/LTV-827_DIP-8.part.json")),
    ("LTV-847_DIP-16", include_str!("../examples/LTV-847_DIP-16.part.json")),
    ("LD1117V_TO-220", include_str!("../examples/LD1117V_TO-220.part.json")),
    ("MP1584EN_SOIC-8EP", include_str!("../examples/MP1584EN_SOIC-8EP.part.json")),
    ("DRV8833_HTSSOP-16", include_str!("../examples/DRV8833_HTSSOP-16.part.json")),
    ("TB6612FNG_SSOP-24", include_str!("../examples/TB6612FNG_SSOP-24.part.json")),
    ("MC34063A_DIP-8", include_str!("../examples/MC34063A_DIP-8.part.json")),
    ("MEJ2D0503SC_SIP-7", include_str!("../examples/MEJ2D0503SC_SIP-7.part.json")),
    ("MEJ2D0505SC_SIP-7", include_str!("../examples/MEJ2D0505SC_SIP-7.part.json")),
    ("MEJ2D0509SC_SIP-7", include_str!("../examples/MEJ2D0509SC_SIP-7.part.json")),
    ("MEJ2D0512SC_SIP-7", include_str!("../examples/MEJ2D0512SC_SIP-7.part.json")),
    ("MEJ2D0515SC_SIP-7", include_str!("../examples/MEJ2D0515SC_SIP-7.part.json")),
    ("MEJ2D1205SC_SIP-7", include_str!("../examples/MEJ2D1205SC_SIP-7.part.json")),
    ("MEJ2D1209SC_SIP-7", include_str!("../examples/MEJ2D1209SC_SIP-7.part.json")),
    ("MEJ2D1212SC_SIP-7", include_str!("../examples/MEJ2D1212SC_SIP-7.part.json")),
    ("MEJ2D1215SC_SIP-7", include_str!("../examples/MEJ2D1215SC_SIP-7.part.json")),
    ("MEJ2D1505SC_SIP-7", include_str!("../examples/MEJ2D1505SC_SIP-7.part.json")),
    ("MEJ2D1509SC_SIP-7", include_str!("../examples/MEJ2D1509SC_SIP-7.part.json")),
    ("MEJ2D1515SC_SIP-7", include_str!("../examples/MEJ2D1515SC_SIP-7.part.json")),
    ("MEJ2S0303SC_SIP-7", include_str!("../examples/MEJ2S0303SC_SIP-7.part.json")),
    ("MEJ2S0305SC_SIP-7", include_str!("../examples/MEJ2S0305SC_SIP-7.part.json")),
    ("MEJ2S0503SC_SIP-7", include_str!("../examples/MEJ2S0503SC_SIP-7.part.json")),
    ("MEJ2S0505SC_SIP-7", include_str!("../examples/MEJ2S0505SC_SIP-7.part.json")),
    ("MEJ2S0509SC_SIP-7", include_str!("../examples/MEJ2S0509SC_SIP-7.part.json")),
    ("MEJ2S0512SC_SIP-7", include_str!("../examples/MEJ2S0512SC_SIP-7.part.json")),
    ("MEJ2S0515SC_SIP-7", include_str!("../examples/MEJ2S0515SC_SIP-7.part.json")),
    ("MEJ2S1203SC_SIP-7", include_str!("../examples/MEJ2S1203SC_SIP-7.part.json")),
    ("MEJ2S1205SC_SIP-7", include_str!("../examples/MEJ2S1205SC_SIP-7.part.json")),
    ("MEJ2S1209SC_SIP-7", include_str!("../examples/MEJ2S1209SC_SIP-7.part.json")),
    ("MEJ2S1212SC_SIP-7", include_str!("../examples/MEJ2S1212SC_SIP-7.part.json")),
    ("MEJ2S1215SC_SIP-7", include_str!("../examples/MEJ2S1215SC_SIP-7.part.json")),
    ("MEJ2S1505SC_SIP-7", include_str!("../examples/MEJ2S1505SC_SIP-7.part.json")),
    ("MEJ2S1509SC_SIP-7", include_str!("../examples/MEJ2S1509SC_SIP-7.part.json")),
    ("MEJ2S1512SC_SIP-7", include_str!("../examples/MEJ2S1512SC_SIP-7.part.json")),
    ("MEJ2S1515SC_SIP-7", include_str!("../examples/MEJ2S1515SC_SIP-7.part.json")),
    ("ICL7660_DIP-8", include_str!("../examples/ICL7660_DIP-8.part.json")),
    ("MMBF5457_SOT-23", include_str!("../examples/MMBF5457_SOT-23.part.json")),
    ("LM2904_DIP-8", include_str!("../examples/LM2904_DIP-8.part.json")),
    ("NJM4558_DIP-8", include_str!("../examples/NJM4558_DIP-8.part.json")),
    ("NJM4559_DIP-8", include_str!("../examples/NJM4559_DIP-8.part.json")),
    ("2SC945_TO-92", include_str!("../examples/2SC945_TO-92.part.json")),
    ("2SK4017_PW-MOLD", include_str!("../examples/2SK4017_PW-MOLD.part.json")),
    ("KSA992_TO-92", include_str!("../examples/KSA992_TO-92.part.json")),
    ("MTB060P06I3_TO-251", include_str!("../examples/MTB060P06I3_TO-251.part.json")),
    ("MTP4835I3_TO-251", include_str!("../examples/MTP4835I3_TO-251.part.json")),
    ("NJM4580_DIP-8", include_str!("../examples/NJM4580_DIP-8.part.json")),
    ("2SK2880_TO-92S", include_str!("../examples/2SK2880_TO-92S.part.json")),
    ("2SK2881_TO-92S", include_str!("../examples/2SK2881_TO-92S.part.json")),
    ("LBR-127HLD", include_str!("../examples/LBR-127HLD.part.json")),
    ("TLP785_DIP-4", include_str!("../examples/TLP785_DIP-4.part.json")),
    ("TLP3062_DIP-6", include_str!("../examples/TLP3062_DIP-6.part.json")),
    ("TLP250H_DIP-8", include_str!("../examples/TLP250H_DIP-8.part.json")),
    ("TLP250_DIP-8", include_str!("../examples/TLP250_DIP-8.part.json")),
    ("TLP241B_DIP-4", include_str!("../examples/TLP241B_DIP-4.part.json")),
    ("TLP241A_DIP-4", include_str!("../examples/TLP241A_DIP-4.part.json")),
    ("TLP225A_DIP-4", include_str!("../examples/TLP225A_DIP-4.part.json")),
    ("TLP627M_DIP-4", include_str!("../examples/TLP627M_DIP-4.part.json")),
    ("TLP624_DIP-4", include_str!("../examples/TLP624_DIP-4.part.json")),
    ("TLP621_DIP-4", include_str!("../examples/TLP621_DIP-4.part.json")),
    ("PS817_DIP-4", include_str!("../examples/PS817_DIP-4.part.json")),
    ("DTC114E_TO-92", include_str!("../examples/DTC114E_TO-92.part.json")),
    ("DTA114E_TO-92", include_str!("../examples/DTA114E_TO-92.part.json")),
    ("MP4104_SIP-10", include_str!("../examples/MP4104_SIP-10.part.json")),
    ("IRF520_TO-220", include_str!("../examples/IRF520_TO-220.part.json")),
    ("L293D_DIP-16", include_str!("../examples/L293D_DIP-16.part.json")),
    ("LM386N-1_DIP-8", include_str!("../examples/LM386N-1_DIP-8.part.json")),
    ("MC7905_TO-220", include_str!("../examples/MC7905_TO-220.part.json")),
    ("MC7906_TO-220", include_str!("../examples/MC7906_TO-220.part.json")),
    ("MC7908_TO-220", include_str!("../examples/MC7908_TO-220.part.json")),
    ("MC7912_TO-220", include_str!("../examples/MC7912_TO-220.part.json")),
    ("MC7915_TO-220", include_str!("../examples/MC7915_TO-220.part.json")),
    ("MC7918_TO-220", include_str!("../examples/MC7918_TO-220.part.json")),
    ("MC7924_TO-220", include_str!("../examples/MC7924_TO-220.part.json")),
    ("LM337_TO-220", include_str!("../examples/LM337_TO-220.part.json")),
    ("L298N_Multiwatt15", include_str!("../examples/L298N_Multiwatt15.part.json")),
    ("BT136-600E_TO-220", include_str!("../examples/BT136-600E_TO-220.part.json")),
    ("BT137-600E_TO-220", include_str!("../examples/BT137-600E_TO-220.part.json")),
    ("BT138-600E_TO-220", include_str!("../examples/BT138-600E_TO-220.part.json")),
    ("BT139-600E_TO-220", include_str!("../examples/BT139-600E_TO-220.part.json")),
    ("BTA16-600B_TO-220", include_str!("../examples/BTA16-600B_TO-220.part.json")),
    ("BTA16-800B_TO-220", include_str!("../examples/BTA16-800B_TO-220.part.json")),
    ("BTA16-600C_TO-220", include_str!("../examples/BTA16-600C_TO-220.part.json")),
    ("BTA16-600SW_TO-220", include_str!("../examples/BTA16-600SW_TO-220.part.json")),
    ("BTA16-800SW_TO-220", include_str!("../examples/BTA16-800SW_TO-220.part.json")),
    ("BTA16-600CW_TO-220", include_str!("../examples/BTA16-600CW_TO-220.part.json")),
    ("BTA16-800CW_TO-220", include_str!("../examples/BTA16-800CW_TO-220.part.json")),
    ("BTA16-600BW_TO-220", include_str!("../examples/BTA16-600BW_TO-220.part.json")),
    ("BTA16-800BW_TO-220", include_str!("../examples/BTA16-800BW_TO-220.part.json")),
    ("BT151-500R_TO-220", include_str!("../examples/BT151-500R_TO-220.part.json")),
    ("BT169D_TO-92", include_str!("../examples/BT169D_TO-92.part.json")),
    ("MOC3021M_DIP-6", include_str!("../examples/MOC3021M_DIP-6.part.json")),
    ("MOC3010M_DIP-6", include_str!("../examples/MOC3010M_DIP-6.part.json")),
    ("MOC3011M_DIP-6", include_str!("../examples/MOC3011M_DIP-6.part.json")),
    ("MOC3012M_DIP-6", include_str!("../examples/MOC3012M_DIP-6.part.json")),
    ("MOC3020M_DIP-6", include_str!("../examples/MOC3020M_DIP-6.part.json")),
    ("MOC3022M_DIP-6", include_str!("../examples/MOC3022M_DIP-6.part.json")),
    ("MOC3023M_DIP-6", include_str!("../examples/MOC3023M_DIP-6.part.json")),
    ("XC6206P332MR_SOT-23", include_str!("../examples/XC6206P332MR_SOT-23.part.json")),
    ("XC6206P302MR_SOT-23", include_str!("../examples/XC6206P302MR_SOT-23.part.json")),
    ("XC6206P502MR_SOT-23", include_str!("../examples/XC6206P502MR_SOT-23.part.json")),
    ("NE5532_SOIC-8", include_str!("../examples/NE5532_SOIC-8.part.json")),
    ("PN2222A_TO-92", include_str!("../examples/PN2222A_TO-92.part.json")),
    ("S8050_SOT-23", include_str!("../examples/S8050_SOT-23.part.json")),
    ("MMBT3904_SOT-23", include_str!("../examples/MMBT3904_SOT-23.part.json")),
    ("MMBT3906_SOT-23", include_str!("../examples/MMBT3906_SOT-23.part.json")),
    ("S8550_SOT-23", include_str!("../examples/S8550_SOT-23.part.json")),
    ("SS14_SMA", include_str!("../examples/SS14_SMA.part.json")),
    ("SS34_SMC", include_str!("../examples/SS34_SMC.part.json")),
    ("PESD5V0V1BL-Q", include_str!("../examples/PESD5V0V1BL-Q.part.json")),
    ("SS33_SMC", include_str!("../examples/SS33_SMC.part.json")),
    ("SS32_SMC", include_str!("../examples/SS32_SMC.part.json")),
    ("SS36_SMC", include_str!("../examples/SS36_SMC.part.json")),
    ("WP7113SGD", include_str!("../examples/WP7113SGD.part.json")),
    ("WP7113SYD", include_str!("../examples/WP7113SYD.part.json")),
    ("WP7113QBC-D", include_str!("../examples/WP7113QBC-D.part.json")),
    ("WP7113QWC-D", include_str!("../examples/WP7113QWC-D.part.json")),
    ("WP154A4SUREQBFZGC", include_str!("../examples/WP154A4SUREQBFZGC.part.json")),
    ("WP7113P3C", include_str!("../examples/WP7113P3C.part.json")),
    ("WP7113SRC-DU", include_str!("../examples/WP7113SRC-DU.part.json")),
    ("WP7113ID", include_str!("../examples/WP7113ID.part.json")),
    ("SEG7_CC_0.56", include_str!("../examples/SEG7_CC_0.56.part.json")),
    ("ARDUINO_NANO", include_str!("../examples/ARDUINO_NANO.part.json")),
    ("PICO2", include_str!("../examples/PICO2.part.json")),
    ("ARDUINO_UNO", include_str!("../examples/ARDUINO_UNO.part.json")),
    ("SHT31_MODULE", include_str!("../examples/SHT31_MODULE.part.json")),
    ("ATTINY85_DIP-8", include_str!("../examples/ATTINY85_DIP-8.part.json")),
    ("MICRO_SERVO", include_str!("../examples/MICRO_SERVO.part.json")),
    ("ARDUINO_MEGA", include_str!("../examples/ARDUINO_MEGA.part.json")),
    ("BUCK_DEMO", include_str!("../examples/BUCK_DEMO.part.json")),
    ("AC3P_10V_50Hz", include_str!("../examples/AC3P_10V_50Hz.part.json")),
    ("CR2032", include_str!("../examples/CR2032.part.json")),
    ("AA_ALKALINE", include_str!("../examples/AA_ALKALINE.part.json")),
    ("LIION_18650", include_str!("../examples/LIION_18650.part.json")),
    ("LIION_18650_CHG", include_str!("../examples/LIION_18650_CHG.part.json")),
    ("TRANS_100V-12V_5VA", include_str!("../examples/TRANS_100V-12V_5VA.part.json")),
    ("TRANS_100V-9V_3VA", include_str!("../examples/TRANS_100V-9V_3VA.part.json")),
    ("TRANS_230V-12V_5VA", include_str!("../examples/TRANS_230V-12V_5VA.part.json")),
    ("LM7809_TO-220", include_str!("../examples/LM7809_TO-220.part.json")),
    ("TL431_SOT-23", include_str!("../examples/TL431_SOT-23.part.json")),
    ("IRF3205_TO-220", include_str!("../examples/IRF3205_TO-220.part.json")),
    ("IRF540N_TO-220", include_str!("../examples/IRF540N_TO-220.part.json")),
    ("IRFZ44N_TO-220", include_str!("../examples/IRFZ44N_TO-220.part.json")),
    ("IRF9540N_TO-220", include_str!("../examples/IRF9540N_TO-220.part.json")),
    ("IRLML6344_SOT-23", include_str!("../examples/IRLML6344_SOT-23.part.json")),
    ("IRLML6401_SOT-23", include_str!("../examples/IRLML6401_SOT-23.part.json")),
    ("IRLB8721_TO-220", include_str!("../examples/IRLB8721_TO-220.part.json")),
    ("TIP120_TO-220", include_str!("../examples/TIP120_TO-220.part.json")),
    ("TIP121_TO-220", include_str!("../examples/TIP121_TO-220.part.json")),
    ("TIP122_TO-220", include_str!("../examples/TIP122_TO-220.part.json")),
    ("TIP125_TO-220", include_str!("../examples/TIP125_TO-220.part.json")),
    ("TIP126_TO-220", include_str!("../examples/TIP126_TO-220.part.json")),
    ("TIP127_TO-220", include_str!("../examples/TIP127_TO-220.part.json")),
    ("ULN2003A_DIP-16", include_str!("../examples/ULN2003A_DIP-16.part.json")),
    ("BD139_TO-126", include_str!("../examples/BD139_TO-126.part.json")),
    ("BD135_TO-126", include_str!("../examples/BD135_TO-126.part.json")),
    ("BD137_TO-126", include_str!("../examples/BD137_TO-126.part.json")),
    ("BD140_TO-126", include_str!("../examples/BD140_TO-126.part.json")),
    ("1N5822_DO-201AD", include_str!("../examples/1N5822_DO-201AD.part.json")),
    ("1N5408_DO-201AD", include_str!("../examples/1N5408_DO-201AD.part.json")),
    ("1N5405_DO-201AD", include_str!("../examples/1N5405_DO-201AD.part.json")),
    ("1N5406_DO-201AD", include_str!("../examples/1N5406_DO-201AD.part.json")),
    ("1N5407_DO-201AD", include_str!("../examples/1N5407_DO-201AD.part.json")),
    ("1N5401_DO-201AD", include_str!("../examples/1N5401_DO-201AD.part.json")),
    ("1N5402_DO-201AD", include_str!("../examples/1N5402_DO-201AD.part.json")),
    ("1N5403_DO-201AD", include_str!("../examples/1N5403_DO-201AD.part.json")),
    ("1N5404_DO-201AD", include_str!("../examples/1N5404_DO-201AD.part.json")),
    ("UF4007_DO-41", include_str!("../examples/UF4007_DO-41.part.json")),
    ("UF4005_DO-41", include_str!("../examples/UF4005_DO-41.part.json")),
    ("UF4006_DO-41", include_str!("../examples/UF4006_DO-41.part.json")),
    ("UF4004_DO-41", include_str!("../examples/UF4004_DO-41.part.json")),
    ("UF4001_DO-41", include_str!("../examples/UF4001_DO-41.part.json")),
    ("UF4002_DO-41", include_str!("../examples/UF4002_DO-41.part.json")),
    ("UF4003_DO-41", include_str!("../examples/UF4003_DO-41.part.json")),
    ("FR107_DO-41", include_str!("../examples/FR107_DO-41.part.json")),
    ("FR101_DO-41", include_str!("../examples/FR101_DO-41.part.json")),
    ("FR102_DO-41", include_str!("../examples/FR102_DO-41.part.json")),
    ("FR103_DO-41", include_str!("../examples/FR103_DO-41.part.json")),
    ("FR104_DO-41", include_str!("../examples/FR104_DO-41.part.json")),
    ("FR105_DO-41", include_str!("../examples/FR105_DO-41.part.json")),
    ("FR106_DO-41", include_str!("../examples/FR106_DO-41.part.json")),
    ("BAT54_SOT-23", include_str!("../examples/BAT54_SOT-23.part.json")),
    ("BAT85S", include_str!("../examples/BAT85S.part.json")),
    ("BAT43", include_str!("../examples/BAT43.part.json")),
    ("1N4742A_DO-41", include_str!("../examples/1N4742A_DO-41.part.json")),
    ("LM35_TO-92", include_str!("../examples/LM35_TO-92.part.json")),
    ("TMP36_TO-92", include_str!("../examples/TMP36_TO-92.part.json")),
    ("NTC_10k_B3950", include_str!("../examples/NTC_10k_B3950.part.json")),
    ("NTCS0805E3103FHT", include_str!("../examples/NTCS0805E3103FHT.part.json")),
    ("NTCS0805E3103FMT", include_str!("../examples/NTCS0805E3103FMT.part.json")),
    ("NTCS0805E3473FHT", include_str!("../examples/NTCS0805E3473FHT.part.json")),
    ("NTCS0805E3104FXT", include_str!("../examples/NTCS0805E3104FXT.part.json")),
    ("PT100", include_str!("../examples/PT100.part.json")),
    ("LDR_GL5528", include_str!("../examples/LDR_GL5528.part.json")),
    ("BPW34", include_str!("../examples/BPW34.part.json")),
    ("PC817_DIP-4", include_str!("../examples/PC817_DIP-4.part.json")),
    ("LTV-817_DIP-4", include_str!("../examples/LTV-817_DIP-4.part.json")),
    ("4N35_DIP-6", include_str!("../examples/4N35_DIP-6.part.json")),
    ("BLM18PG221SN1", include_str!("../examples/BLM18PG221SN1.part.json")),
    ("BLM18AG601SN1", include_str!("../examples/BLM18AG601SN1.part.json")),
    ("BLM18PG300SN1", include_str!("../examples/BLM18PG300SN1.part.json")),
    ("BLM18PG330SN1", include_str!("../examples/BLM18PG330SN1.part.json")),
    ("BLM18PG600SN1", include_str!("../examples/BLM18PG600SN1.part.json")),
    ("BLM18PG121SN1", include_str!("../examples/BLM18PG121SN1.part.json")),
    ("BLM18PG181SN1", include_str!("../examples/BLM18PG181SN1.part.json")),
    ("BLM18PG331SN1", include_str!("../examples/BLM18PG331SN1.part.json")),
    ("BLM18PG471SN1", include_str!("../examples/BLM18PG471SN1.part.json")),
    ("BLM18AG121SN1", include_str!("../examples/BLM18AG121SN1.part.json")),
    ("BLM18AG151SN1", include_str!("../examples/BLM18AG151SN1.part.json")),
    ("BLM18AG221SN1", include_str!("../examples/BLM18AG221SN1.part.json")),
    ("BLM18AG331SN1", include_str!("../examples/BLM18AG331SN1.part.json")),
    ("BLM18AG471SN1", include_str!("../examples/BLM18AG471SN1.part.json")),
    ("BLM18AG102SN1", include_str!("../examples/BLM18AG102SN1.part.json")),
    ("DLW21SN900SQ2", include_str!("../examples/DLW21SN900SQ2.part.json")),
    ("744232090", include_str!("../examples/744232090.part.json")),
    ("744821110", include_str!("../examples/744821110.part.json")),
    ("FUSE_1A", include_str!("../examples/FUSE_1A.part.json")),
    ("MF-MSMF150_24X", include_str!("../examples/MF-MSMF150_24X.part.json")),
    ("BUZZER_5V", include_str!("../examples/BUZZER_5V.part.json")),
    ("MOV_14V", include_str!("../examples/MOV_14V.part.json")),
    ("SS49E_TO-92", include_str!("../examples/SS49E_TO-92.part.json")),
    ("ACS712-05B_SOIC-8", include_str!("../examples/ACS712-05B_SOIC-8.part.json")),
    ("INA180A1_SOT-23-5", include_str!("../examples/INA180A1_SOT-23-5.part.json")),
    ("INA180A2_SOT-23-5", include_str!("../examples/INA180A2_SOT-23-5.part.json")),
    ("INA180A3_SOT-23-5", include_str!("../examples/INA180A3_SOT-23-5.part.json")),
    ("ADS124S08_VQFN-32", include_str!("../examples/ADS124S08_VQFN-32.part.json")),
    ("ADS124S08_TQFP-32", include_str!("../examples/ADS124S08_TQFP-32.part.json")),
    ("BAV199_SOT-23", include_str!("../examples/BAV199_SOT-23.part.json")),
    ("TQ2-L2-5V", include_str!("../examples/TQ2-L2-5V.part.json")),
    ("ADG2712_LGA-16", include_str!("../examples/ADG2712_LGA-16.part.json")),
    ("TMUX1101_SOT-23-5", include_str!("../examples/TMUX1101_SOT-23-5.part.json")),
    ("ADR4525_SOIC-8", include_str!("../examples/ADR4525_SOIC-8.part.json")),
    ("REF5025_SOIC-8", include_str!("../examples/REF5025_SOIC-8.part.json")),
    ("REF5020_SOIC-8", include_str!("../examples/REF5020_SOIC-8.part.json")),
    ("REF5030_SOIC-8", include_str!("../examples/REF5030_SOIC-8.part.json")),
    ("REF5040_SOIC-8", include_str!("../examples/REF5040_SOIC-8.part.json")),
    ("REF5045_SOIC-8", include_str!("../examples/REF5045_SOIC-8.part.json")),
    ("REF5050_SOIC-8", include_str!("../examples/REF5050_SOIC-8.part.json")),
    ("REF5010_SOIC-8", include_str!("../examples/REF5010_SOIC-8.part.json")),
    ("LP5907-4.5_SOT-23-5", include_str!("../examples/LP5907-4.5_SOT-23-5.part.json")),
    ("LT3045_MSOP-12", include_str!("../examples/LT3045_MSOP-12.part.json")),
    ("ADP7142ARDZ-1.8_SOIC-8-EP", include_str!("../examples/ADP7142ARDZ-1.8_SOIC-8-EP.part.json")),
    ("ADP7142ARDZ-2.5_SOIC-8-EP", include_str!("../examples/ADP7142ARDZ-2.5_SOIC-8-EP.part.json")),
    ("ADP7142ARDZ-3.3_SOIC-8-EP", include_str!("../examples/ADP7142ARDZ-3.3_SOIC-8-EP.part.json")),
    ("ADP7142ARDZ-5.0_SOIC-8-EP", include_str!("../examples/ADP7142ARDZ-5.0_SOIC-8-EP.part.json")),
    ("ADP7142ARDZ_SOIC-8-EP", include_str!("../examples/ADP7142ARDZ_SOIC-8-EP.part.json")),
    ("ADP7118ARDZ-1.8_SOIC-8-EP", include_str!("../examples/ADP7118ARDZ-1.8_SOIC-8-EP.part.json")),
    ("ADP7118ARDZ-2.5_SOIC-8-EP", include_str!("../examples/ADP7118ARDZ-2.5_SOIC-8-EP.part.json")),
    ("ADP7118ARDZ-3.3_SOIC-8-EP", include_str!("../examples/ADP7118ARDZ-3.3_SOIC-8-EP.part.json")),
    ("ADP7118ARDZ-5.0_SOIC-8-EP", include_str!("../examples/ADP7118ARDZ-5.0_SOIC-8-EP.part.json")),
    ("ADP7118ARDZ_SOIC-8-EP", include_str!("../examples/ADP7118ARDZ_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-1.5-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-1.5-R7_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-1.8-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-1.8-R7_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-2.5-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-2.5-R7_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-3.0-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-3.0-R7_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-3.3-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-3.3-R7_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-5.0-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-5.0-R7_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-9.0-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-9.0-R7_SOIC-8-EP.part.json")),
    ("ADP7102ARDZ-R7_SOIC-8-EP", include_str!("../examples/ADP7102ARDZ-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-1.5-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-1.5-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-1.8-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-1.8-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-2.5-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-2.5-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-3.0-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-3.0-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-3.3-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-3.3-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-5.0-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-5.0-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-9.0-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-9.0-R7_SOIC-8-EP.part.json")),
    ("ADP7104ARDZ-R7_SOIC-8-EP", include_str!("../examples/ADP7104ARDZ-R7_SOIC-8-EP.part.json")),
    ("TPS62933_SOT583", include_str!("../examples/TPS62933_SOT583.part.json")),
];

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

pub mod bundle;
pub mod capfamily;
pub mod mlcc;
pub mod choose;
pub mod coil;
pub mod diode;
pub mod drumfam;
pub mod esdarray;
pub mod elcap;
pub mod isodcdc;
pub mod fit;
pub mod kicad;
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
mod winding_tests;

