//! Creepage distance: how far apart over the board's surface two copper shapes must be for the voltage between them. Dust and
//! moisture make the surface a weak conductor (`surfleak`), and a voltage across a short surface path tracks (a carbonised path
//! grows and shorts it). IEC 60664-1 (Table F.4, the same figures as IEC 60950-1 Table 2N) gives the distance by the working
//! voltage, the pollution degree of the place (1 dry and clean or coated, 2 occasional condensation, 3 conductive dust and
//! condensation: an outdoor unit) and the insulation's material group by its tracking index (FR-4 is IIIa). Between the rows the
//! standard allows linear interpolation, which is used here.
//!
//! The voltage between two nets comes from the circuit's transient run (`CreepInput`): the largest |Va − Vb| over the run. The
//! standard asks for the r.m.s. working voltage; the peak is the same for a DC bus and on the safe side for AC (141 V for 100 V
//! mains). Only the outer faces are checked (inside the board the insulation is solid), only pairs above `min_volts` (50 V), and only
//! the pairs that need more than the board's clearance rule (the rule check looks after the rest). A drilled hole or slot at least `groove_mm` wide across the path
//! makes it go round the slot's ends (narrower grooves are jumped, as the standard says); a board edge or a second slot in the way is
//! not followed (the path then is somewhat longer than measured, never shorter).

use crate::drc::geo::{closest_points, dist, seg_seg, Geo};
use crate::model::*;
use crate::surfleak::{outer_copper, OuterCopper};

/// The working voltages of the table's rows (V r.m.s. or DC).
pub const VOLTS: [f64; 21] = [10.0, 12.5, 16.0, 20.0, 25.0, 32.0, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 320.0, 400.0, 500.0, 630.0, 800.0, 1000.0];

/// Creepage distances (mm), IEC 60664-1 Table F.4. The columns: printed wiring material at pollution degree 1 and 2 (any material
/// group but IIIb), then pollution degree 1 (any group), 2 (groups I, II, III) and 3 (groups I, II, III).
pub const TABLE: [[f64; 9]; 21] = [
    [0.025, 0.04, 0.08, 0.4, 0.4, 0.4, 1.0, 1.0, 1.0],
    [0.025, 0.04, 0.09, 0.42, 0.42, 0.42, 1.05, 1.05, 1.05],
    [0.025, 0.04, 0.1, 0.45, 0.45, 0.45, 1.1, 1.1, 1.1],
    [0.025, 0.04, 0.11, 0.48, 0.48, 0.48, 1.2, 1.2, 1.2],
    [0.025, 0.04, 0.125, 0.5, 0.5, 0.5, 1.25, 1.25, 1.25],
    [0.025, 0.04, 0.14, 0.53, 0.53, 0.53, 1.3, 1.3, 1.3],
    [0.025, 0.04, 0.16, 0.56, 0.8, 1.1, 1.4, 1.6, 1.8],
    [0.025, 0.04, 0.18, 0.6, 0.85, 1.2, 1.5, 1.7, 1.9],
    [0.04, 0.063, 0.2, 0.63, 0.9, 1.25, 1.6, 1.8, 2.0],
    [0.063, 0.1, 0.22, 0.67, 0.95, 1.3, 1.7, 1.9, 2.1],
    [0.1, 0.16, 0.25, 0.71, 1.0, 1.4, 1.8, 2.0, 2.2],
    [0.16, 0.25, 0.28, 0.75, 1.05, 1.5, 1.9, 2.1, 2.4],
    [0.25, 0.4, 0.32, 0.8, 1.1, 1.6, 2.0, 2.2, 2.5],
    [0.4, 0.63, 0.42, 1.0, 1.4, 2.0, 2.5, 2.8, 3.2],
    [0.56, 1.0, 0.56, 1.25, 1.8, 2.5, 3.2, 3.6, 4.0],
    [0.75, 1.6, 0.75, 1.6, 2.2, 3.2, 4.0, 4.5, 5.0],
    [1.0, 2.0, 1.0, 2.0, 2.8, 4.0, 5.0, 5.6, 6.3],
    [1.3, 2.5, 1.3, 2.5, 3.6, 5.0, 6.3, 7.1, 8.0],
    [1.8, 3.2, 1.8, 3.2, 4.5, 6.3, 8.0, 9.0, 10.0],
    [2.4, 4.0, 2.4, 4.0, 5.6, 8.0, 10.0, 11.0, 12.5],
    [3.2, 5.0, 3.2, 5.0, 7.1, 10.0, 12.5, 14.0, 16.0],
];

/// The material group of the insulation, by its comparative tracking index (CTI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// CTI 600 and above (ceramics, some special laminates).
    I,
    /// CTI 400 to 600.
    II,
    /// CTI 175 to 400: ordinary FR-4.
    IIIa,
    /// CTI 100 to 175: paper phenolic and other cheap laminates.
    IIIb,
}

impl Material {
    pub const ALL: [Material; 4] = [Material::I, Material::II, Material::IIIa, Material::IIIb];

    pub fn name(self) -> &'static str {
        match self {
            Material::I => "I",
            Material::II => "II",
            Material::IIIa => "IIIa",
            Material::IIIb => "IIIb",
        }
    }

    pub fn parse(s: &str) -> Option<Material> {
        Material::ALL.into_iter().find(|m| m.name().eq_ignore_ascii_case(s))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreepSettings {
    /// 1 dry and clean (or under a conformal coating), 2 occasional condensation (indoors), 3 conductive dust and condensation
    /// (an outdoor unit, a kitchen).
    pub pollution: u8,
    pub material: Material,
    /// The printed-wiring columns (smaller at pollution degree 1 and 2; not for IIIb): what the standard allows on a board's
    /// surface when the product's standard says so.
    pub printed: bool,
    /// Pairs at no more than this voltage are not checked (V): the table asks for distance at 10 V too, but tracking over a dirty
    /// surface (a carbonised path that shorts) is a matter of mains and bus voltages; below that the clearance rule does.
    pub min_volts: f64,
}

/// The default of `CreepSettings::min_volts` (V).
pub const MIN_VOLTS: f64 = 50.0;

impl Default for CreepSettings {
    fn default() -> Self {
        Self { pollution: 2, material: Material::IIIa, printed: false, min_volts: MIN_VOLTS }
    }
}

impl CreepSettings {
    fn column(&self) -> usize {
        let pd = self.pollution.clamp(1, 3);
        let group = match self.material {
            Material::I => 0,
            Material::II => 1,
            Material::IIIa | Material::IIIb => 2,
        };
        match pd {
            1 | 2 if self.printed && self.material != Material::IIIb => (pd - 1) as usize,
            1 => 2,
            2 => 3 + group,
            _ => 6 + group,
        }
    }

    /// What the settings are, for a message: 「汚れの程度 2・材料 IIIa」.
    pub fn label(&self) -> String {
        let printed = if self.column() < 2 { "・基板の列" } else { "" };
        format!("汚れの程度 {}・材料 {}{printed}", self.pollution.clamp(1, 3), self.material.name())
    }
}

/// The creepage distance (mm) the voltage needs, and whether the voltage is past the table's end (1000 V: taken in proportion).
pub fn required_mm(volts: f64, s: &CreepSettings) -> (f64, bool) {
    let col = s.column();
    let v = volts.abs();
    let last = VOLTS.len() - 1;
    if v <= VOLTS[0] {
        return (TABLE[0][col], false);
    }
    if v > VOLTS[last] {
        return (TABLE[last][col] * v / VOLTS[last], true);
    }
    let k = VOLTS.iter().position(|&x| x >= v).unwrap_or(last).max(1);
    let t = (v - VOLTS[k - 1]) / (VOLTS[k] - VOLTS[k - 1]);
    (TABLE[k - 1][col] + t * (TABLE[k][col] - TABLE[k - 1][col]), false)
}

/// The narrowest groove (a slot, a gap) the path goes round instead of jumping (mm): 0.25, 1.0 and 1.5 at pollution degree 1, 2, 3.
pub fn groove_mm(pollution: u8) -> f64 {
    match pollution {
        0 | 1 => 0.25,
        2 => 1.0,
        _ => 1.5,
    }
}

/// Each net's voltage over the circuit's run, all on one time grid (V).
#[derive(Clone, Debug, Default)]
pub struct CreepInput {
    pub nets: Vec<(String, Vec<f64>)>,
}

impl CreepInput {
    /// From a run's signals: the `V(net)` ones of outside nets (a name with a dot is a node inside a part's model), with GND at 0 V.
    pub fn from_signals<'a>(signals: impl IntoIterator<Item = (&'a str, &'a [f64])>) -> CreepInput {
        let mut nets: Vec<(String, Vec<f64>)> = signals
            .into_iter()
            .filter_map(|(name, v)| {
                let net = name.strip_prefix("V(")?.strip_suffix(')')?;
                (!net.contains('.') && !net.contains(',')).then(|| (net.to_string(), v.to_vec()))
            })
            .collect();
        if !nets.iter().any(|(n, _)| n.eq_ignore_ascii_case("GND")) {
            let len = nets.first().map_or(1, |n| n.1.len());
            nets.push(("GND".into(), vec![0.0; len]));
        }
        CreepInput { nets }
    }
}

/// Two nets whose copper is closer over the surface than their voltage needs.
#[derive(Clone, Debug, PartialEq)]
pub struct CreepFinding {
    pub side: Side,
    pub a: String,
    pub b: String,
    /// The largest voltage between them in the run (V).
    pub volts: f64,
    pub need_mm: f64,
    /// The surface path there is (mm): straight across, or round a slot in the way (`around_slot`).
    pub gap_mm: f64,
    pub around_slot: bool,
    /// The middle of the narrowest spot.
    pub at: Point,
    /// When the two nearest shapes are pads of one part: the part (its footprint fixes the gap).
    pub same_part: Option<String>,
    /// The voltage is past the table's 1000 V (the distance is taken in proportion).
    pub beyond_table: bool,
    /// The same spot is short on the other face as well (through-hole pads): one finding for both.
    pub both_sides: bool,
}

impl CreepFinding {
    pub fn message(&self, s: &CreepSettings) -> String {
        let side = if self.both_sides { "表と裏" } else if self.side == Side::Bottom { "裏面" } else { "表面" };
        let round = if self.around_slot { " (スリットを回り込んでも)" } else { "" };
        let beyond = if self.beyond_table { "。1000 V を超える分は表の外で、比例で見ています" } else { "" };
        let fix = match &self.same_part {
            Some(r) => format!(
                "同じ部品 {r} のパッドどうしで、部品の形で決まる隙間です。パッドの間に幅 {} mm 以上のスリットを入れるか、防湿コーティングをかけます (汚れの程度 1 として扱えます)",
                groove_mm(s.pollution)
            ),
            None => format!("銅を離すか、間に幅 {} mm 以上のスリットを入れるか、防湿コーティングをかけます (汚れの程度 1 として扱えます)", groove_mm(s.pollution)),
        };
        format!(
            "{side} {} と {} の沿面距離 {:.2} mm{round} が、{:.0} V に要る {:.2} mm ({}) より短いです{beyond}。汚れと湿気で表面を電気が伝い、焦げた道 (トラッキング) ができて短絡するおそれがあります。{fix}",
            self.a, self.b, self.gap_mm, self.volts, self.need_mm, s.label()
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct CreepReport {
    /// Shortest of what is needed first (the ratio gap ÷ need).
    pub findings: Vec<CreepFinding>,
    /// How many pairs of nets needed more than the clearance rule and were measured.
    pub pairs_checked: usize,
    /// Nets on the board with copper that the run has no voltage of (not checked).
    pub unknown: Vec<String>,
}

/// One net's copper on a face, with the box round it.
struct NetCopper {
    items: Vec<(Geo, Point, Point, Option<usize>)>,
    lo: Point,
    hi: Point,
}

fn boxes_apart(lo1: Point, hi1: Point, lo2: Point, hi2: Point, margin: f64) -> bool {
    lo1.x > hi2.x + margin || lo2.x > hi1.x + margin || lo1.y > hi2.y + margin || lo2.y > hi1.y + margin
}

fn geo_box(g: &Geo) -> (Point, Point) {
    match *g {
        Geo::Cap { a, b, r } => (Point::new(a.x.min(b.x) - r, a.y.min(b.y) - r), Point::new(a.x.max(b.x) + r, a.y.max(b.y) + r)),
        Geo::Rect { c, hw, hh, r } => (Point::new(c.x - hw - r, c.y - hh - r), Point::new(c.x + hw + r, c.y + hh + r)),
    }
}

/// The surface path from `p` to `q` round the widest hole or slot (at least `groove` wide) across the straight line: over the end of
/// the slot nearer the way; the straight line when none is in the way.
fn around_holes(p: Point, q: Point, holes: &[Geo], groove: f64) -> (f64, bool) {
    let straight = p.dist(q);
    let mut best = (straight, false);
    for h in holes {
        let Geo::Cap { a, b, r } = *h else { continue };
        if 2.0 * r + 1e-9 < groove || seg_seg(p, q, a, b) >= r {
            continue;
        }
        // the two points to go over: past the slot's ends along its length, or, for a round hole, to either side of the line
        let ends = if a.dist(b) > 1e-9 {
            let l = a.dist(b);
            let (ux, uy) = ((b.x - a.x) / l, (b.y - a.y) / l);
            [Point::new(a.x - ux * r, a.y - uy * r), Point::new(b.x + ux * r, b.y + uy * r)]
        } else {
            let (nx, ny) = if straight > 1e-12 { (-(q.y - p.y) / straight, (q.x - p.x) / straight) } else { (0.0, 1.0) };
            [Point::new(a.x + nx * r, a.y + ny * r), Point::new(a.x - nx * r, a.y - ny * r)]
        };
        let way = ends.iter().map(|e| p.dist(*e) + e.dist(q)).fold(f64::INFINITY, f64::min);
        if way > best.0 {
            best = (way, true);
        }
    }
    best
}

/// The pairs of nets on the outer faces closer over the surface than their voltage needs.
pub fn check(board: &Board, input: &CreepInput, s: &CreepSettings) -> Result<CreepReport, String> {
    if board.outline.len() < 3 {
        return Err("基板の外形がありません".into());
    }
    if input.nets.is_empty() {
        return Err("ネットの電圧がありません。回路図の過渡解析が要ります".into());
    }
    let OuterCopper { nets, shapes, fills, holes } = outer_copper(board);
    let wave: Vec<Option<&Vec<f64>>> = nets.iter().map(|n| input.nets.iter().find(|(m, _)| !n.is_empty() && m.eq_ignore_ascii_case(n)).map(|x| &x.1)).collect();
    let range: Vec<(f64, f64)> = wave.iter().map(|w| w.map_or((0.0, 0.0), |v| v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x))))).collect();
    let floor = board.rules.min_clearance;
    let groove = groove_mm(s.pollution);
    let mut report = CreepReport::default();
    let mut has_copper = vec![false; nets.len()];
    let mut measured: std::collections::HashSet<(usize, usize)> = Default::default();
    for (k, side) in [Side::Top, Side::Bottom].into_iter().enumerate() {
        let mut by_net: Vec<NetCopper> = (0..nets.len()).map(|_| NetCopper { items: vec![], lo: Point::new(f64::MAX, f64::MAX), hi: Point::new(f64::MIN, f64::MIN) }).collect();
        let mut add = |n: usize, g: Geo, pad: Option<usize>| {
            let (lo, hi) = geo_box(&g);
            let c = &mut by_net[n];
            c.lo = Point::new(c.lo.x.min(lo.x), c.lo.y.min(lo.y));
            c.hi = Point::new(c.hi.x.max(hi.x), c.hi.y.max(hi.y));
            c.items.push((g, lo, hi, pad));
        };
        for sh in &shapes[k] {
            add(sh.net, sh.geo, sh.pad);
        }
        for (n, f) in &fills[k] {
            for ring in std::iter::once(&f.outer).chain(&f.holes) {
                for (&p, &q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    add(*n, Geo::Cap { a: p, b: q, r: 0.0 }, None);
                }
            }
        }
        for n in 1..nets.len() {
            has_copper[n] |= !by_net[n].items.is_empty();
        }
        for i in 1..nets.len() {
            let (Some(wi), false) = (wave[i], by_net[i].items.is_empty()) else { continue };
            for j in i + 1..nets.len() {
                let (Some(wj), false) = (wave[j], by_net[j].items.is_empty()) else { continue };
                // at most this voltage between them, from each net's range: most pairs stop here
                let bound = (range[i].1 - range[j].0).max(range[j].1 - range[i].0);
                if bound <= s.min_volts || required_mm(bound, s).0 <= floor {
                    continue;
                }
                let volts = wi.iter().zip(wj).fold(0.0_f64, |m, (a, b)| m.max((a - b).abs()));
                let (need, beyond) = required_mm(volts, s);
                if volts <= s.min_volts || need <= floor || boxes_apart(by_net[i].lo, by_net[i].hi, by_net[j].lo, by_net[j].hi, need) {
                    continue;
                }
                measured.insert((i, j));
                let mut best: Option<(f64, usize, usize)> = None;
                for (x, xi) in by_net[i].items.iter().zip(0..) {
                    for (y, yi) in by_net[j].items.iter().zip(0..) {
                        if boxes_apart(x.1, x.2, y.1, y.2, need) {
                            continue;
                        }
                        let d = dist(&x.0, &y.0);
                        if d < need && best.is_none_or(|b| d < b.0) {
                            best = Some((d, xi, yi));
                        }
                    }
                }
                let Some((_, xi, yi)) = best else { continue };
                let (x, y) = (&by_net[i].items[xi], &by_net[j].items[yi]);
                let (p, q) = closest_points(&x.0, &y.0);
                let (path, around) = around_holes(p, q, &holes, groove);
                if path + 1e-9 >= need {
                    continue;
                }
                let same_part = match (x.3, y.3) {
                    (Some(a), Some(b)) if !board.pads[a].refdes.is_empty() && board.pads[a].refdes == board.pads[b].refdes => Some(board.pads[a].refdes.clone()),
                    _ => None,
                };
                let at = Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
                if let Some(f) = report.findings.iter_mut().find(|f| f.a == nets[i] && f.b == nets[j] && f.at.dist(at) < 0.01 && (f.gap_mm - path).abs() < 0.01) {
                    f.both_sides = true;
                    continue;
                }
                report.findings.push(CreepFinding {
                    side,
                    a: nets[i].clone(),
                    b: nets[j].clone(),
                    volts,
                    need_mm: need,
                    gap_mm: path,
                    around_slot: around,
                    at,
                    same_part,
                    beyond_table: beyond,
                    both_sides: false,
                });
            }
        }
    }
    report.pairs_checked = measured.len();
    report.unknown = (1..nets.len()).filter(|&n| has_copper[n] && wave[n].is_none()).map(|n| nets[n].clone()).collect();
    report.findings.sort_by(|a, b| (a.gap_mm / a.need_mm).total_cmp(&(b.gap_mm / b.need_mm)));
    Ok(report)
}

/// The findings as rule-check findings (marked on the board, listed with the DRC's).
pub fn violations(report: &CreepReport, s: &CreepSettings) -> Vec<crate::drc::Violation> {
    report.findings.iter().map(|f| crate::drc::Violation { message: f.message(s), at: f.at }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(b: &mut Board, x: f64, net: &str, refdes: &str) {
        let mut p = Pad::new(Point::new(x, 10.0), PadShape::Rect { w: 2.0, h: 2.0 }, None, Side::Top);
        p.net = net.into();
        p.refdes = refdes.into();
        b.pads.push(p);
    }

    /// A 280 V pad and a GND pad 2 mm apart (edge to edge), of two parts or of one.
    fn board(one_part: bool) -> Board {
        let mut b = Board::new("t", 30.0, 20.0);
        pad(&mut b, 10.0, "HV", "Q1");
        pad(&mut b, 14.0, "GND", if one_part { "Q1" } else { "R1" });
        b
    }

    fn input(volts: f64) -> CreepInput {
        CreepInput::from_signals([("V(HV)", &[0.0, volts, volts * 0.5][..]), ("V(Q1.di)", &[0.0, 900.0, 0.0][..])])
    }

    #[test]
    fn the_table_is_read_by_the_column_and_between_the_rows() {
        let s = CreepSettings::default();
        assert_eq!(required_mm(250.0, &s), (2.5, false));
        assert!((required_mm(280.0, &s).0 - (2.5 + 0.7 * 30.0 / 70.0)).abs() < 1e-9);
        assert_eq!(required_mm(3.0, &s).0, 0.4, "below the first row: the first row");
        let pwb = CreepSettings { printed: true, ..s };
        assert_eq!(required_mm(250.0, &pwb).0, 1.0);
        // the printed-wiring columns are not for IIIb nor for pollution degree 3
        assert_eq!(required_mm(250.0, &CreepSettings { material: Material::IIIb, ..pwb }).0, 2.5);
        assert_eq!(required_mm(250.0, &CreepSettings { pollution: 3, ..pwb }).0, 4.0);
        assert_eq!(required_mm(250.0, &CreepSettings { pollution: 1, ..s }).0, 0.56);
        assert_eq!(required_mm(250.0, &CreepSettings { material: Material::I, ..s }).0, 1.25);
        assert_eq!(required_mm(2000.0, &s), (20.0, true));
    }

    #[test]
    fn a_bus_too_near_ground_is_found_and_a_wide_slot_between_lengthens_the_path() {
        let s = CreepSettings::default();
        let r = check(&board(false), &input(280.0), &s).unwrap();
        assert_eq!(r.findings.len(), 1, "{r:?}");
        let f = &r.findings[0];
        assert_eq!((f.a.as_str(), f.b.as_str(), f.side), ("HV", "GND", Side::Top));
        assert!((f.gap_mm - 2.0).abs() < 1e-9 && (f.need_mm - 2.8).abs() < 1e-9 && (f.volts - 280.0).abs() < 1e-9, "{f:?}");
        assert!((f.at.x - 12.0).abs() < 1e-9 && f.same_part.is_none() && !f.around_slot);
        assert!(f.message(&s).contains("2.80 mm"), "{}", f.message(&s));
        // coated (pollution degree 1): 0.75 mm is enough
        assert!(check(&board(false), &input(280.0), &CreepSettings { pollution: 1, ..s }).unwrap().findings.is_empty());
        // a 1.2 mm slot 6 mm long between them: round its end, 2 × √(1² + 3²) ≈ 6.3 mm
        let mut b = board(false);
        b.holes.push(Hole { pos: Point::new(12.0, 10.0), drill: 1.2, slot: 6.0, slot_v: true, refdes: String::new() });
        assert!(check(&b, &input(280.0), &s).unwrap().findings.is_empty());
        // a 0.5 mm slot is jumped (narrower than 1 mm at pollution degree 2)
        b.holes[0].drill = 0.5;
        assert_eq!(check(&b, &input(280.0), &s).unwrap().findings.len(), 1);
        // a short wide slot: round it, still short of 2.8 mm? 1.2 × 1.4 mm: about 2 × √(1² + 0.7²) ≈ 2.44 mm
        b.holes[0] = Hole { pos: Point::new(12.0, 10.0), drill: 1.2, slot: 1.4, slot_v: true, refdes: String::new() };
        let f = check(&b, &input(280.0), &s).unwrap().findings.remove(0);
        assert!(f.around_slot && (2.3..2.6).contains(&f.gap_mm), "{f:?}");
    }

    #[test]
    fn low_voltages_unknown_nets_and_pads_of_one_part() {
        let s = CreepSettings::default();
        // 40 V is below the voltages checked; with them lowered, 40 V needs 0.56 mm: under the 2 mm gap
        assert!(check(&board(false), &input(40.0), &s).unwrap().findings.is_empty());
        assert!(check(&board(false), &input(40.0), &CreepSettings { min_volts: 0.0, ..s }).unwrap().findings.is_empty());
        // a close pair at 40 V is found only once the voltages checked go down to it
        let mut near = board(false);
        near.pads[1].pos.x = 12.3;
        assert!(check(&near, &input(40.0), &s).unwrap().findings.is_empty());
        assert_eq!(check(&near, &input(40.0), &CreepSettings { min_volts: 0.0, ..s }).unwrap().findings.len(), 1);
        // pads of one part: said so (its footprint fixes the gap)
        let f = check(&board(true), &input(280.0), &s).unwrap().findings.remove(0);
        assert_eq!(f.same_part.as_deref(), Some("Q1"));
        assert!(f.message(&s).contains("同じ部品 Q1"));
        // a net the run has no voltage of is not checked, and listed
        let mut b = board(false);
        b.pads[0].net = "X".into();
        let r = check(&b, &input(280.0), &s).unwrap();
        assert!(r.findings.is_empty() && r.unknown == vec!["X".to_string()], "{r:?}");
        // through-hole pads: one finding for both faces
        let mut b = board(false);
        for p in &mut b.pads {
            p.drill = Some(1.0);
        }
        let r = check(&b, &input(280.0), &s).unwrap();
        assert!(r.findings.len() == 1 && r.findings[0].both_sides && r.findings[0].message(&s).starts_with("表と裏"), "{r:?}");
        // a node inside a part's model is not a net
        assert!(!input(1.0).nets.iter().any(|n| n.0.contains('.')));
    }
}
