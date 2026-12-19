//! Several sheets in one schematic. The sheet being edited lives in the fields of `Schematic` itself
//! (`components`, `wires`, `labels`, `erc_skip`); the others are parked in `sheets` (the entry of the
//! active sheet is empty). Net labels and power symbols are global: the same name is the same net on every sheet.
//! The netlist, ERC and the simulation work on `flat()`, all sheets side by side in one big sheet.

use crate::*;
use std::borrow::Cow;

/// Grid steps between the sheets in `flat()`: far enough that wires of different sheets never touch.
pub const SHEET_STRIDE: i32 = 100_000;

/// A sheet that is not being edited (and, in `Schematic::sheets`, the place of the one that is: empty).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buses: Vec<Wire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub erc_skip: Vec<(Pt, Pt)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<SheetPort>,
}

/// The sheet number and the place on that sheet of a point of the flat sheet.
pub fn sheet_of(p: Pt) -> (usize, Pt) {
    let k = (p.0 + SHEET_STRIDE / 2).div_euclid(SHEET_STRIDE).max(0);
    (k as usize, (p.0 - k * SHEET_STRIDE, p.1))
}

impl Schematic {
    /// Number of sheets (1 for a sheet that was never split).
    pub fn sheet_count(&self) -> usize {
        self.sheets.len().max(1)
    }

    /// The part `refdes` on any sheet (the one being edited first, then the parked ones), not the copies inside sheet symbols.
    pub fn part(&self, refdes: &str) -> Option<&Component> {
        self.all_parts().find(|c| c.refdes == refdes)
    }

    /// The parts of every sheet (the one being edited first), not the copies inside sheet symbols.
    pub fn all_parts(&self) -> impl Iterator<Item = &Component> {
        self.components.iter().chain(self.sheets.iter().flat_map(|s| s.components.iter()))
    }

    /// `part`, to change it where it lives.
    pub fn part_mut(&mut self, refdes: &str) -> Option<&mut Component> {
        self.components.iter_mut().chain(self.sheets.iter_mut().flat_map(|s| s.components.iter_mut())).find(|c| c.refdes == refdes)
    }

    /// The name of sheet `k`; a place (slot) of the flat sheet beyond the sheets is a copy of a child sheet: "child (instance)".
    pub fn sheet_name(&self, k: usize) -> String {
        if k >= self.sheets.len().max(1) {
            if let Some(i) = self.instances().into_iter().find(|i| i.slot == k) {
                return format!("{} ({})", self.sheet_name(i.sheet), i.path.join("."));
            }
        }
        self.sheets.get(k).map(|s| s.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("シート{}", k + 1))
    }

    /// All sheets as one, every sheet symbol replaced by a copy of its child sheet (see `hierarchy.rs`): the sheet `k` that no
    /// symbol refers to is moved `k * SHEET_STRIDE` to the right. A single sheet is returned as it is.
    pub fn flat(&self) -> Cow<'_, Schematic> {
        if self.sheets.is_empty() {
            return Cow::Borrowed(self);
        }
        Cow::Owned(self.expand())
    }

    /// Puts the editing fields away into the active sheet's place.
    fn park(&mut self) {
        let a = self.active_sheet;
        let s = &mut self.sheets[a];
        s.components = std::mem::take(&mut self.components);
        s.wires = std::mem::take(&mut self.wires);
        s.labels = std::mem::take(&mut self.labels);
        s.buses = std::mem::take(&mut self.buses);
        s.erc_skip = std::mem::take(&mut self.erc_skip);
        s.ports = std::mem::take(&mut self.ports);
    }

    /// Takes sheet `k` into the editing fields (they must be empty).
    fn unpark(&mut self, k: usize) {
        let s = &mut self.sheets[k];
        self.components = std::mem::take(&mut s.components);
        self.wires = std::mem::take(&mut s.wires);
        self.labels = std::mem::take(&mut s.labels);
        self.buses = std::mem::take(&mut s.buses);
        self.erc_skip = std::mem::take(&mut s.erc_skip);
        self.ports = std::mem::take(&mut s.ports);
        self.active_sheet = k;
    }

    /// Edit sheet `k` from now on. False when there is no such sheet.
    pub fn switch_sheet(&mut self, k: usize) -> bool {
        if k >= self.sheets.len() {
            return false;
        }
        if k != self.active_sheet {
            self.park();
            self.unpark(k);
        }
        true
    }

    /// A new empty sheet, which becomes the one being edited. Returns its number.
    pub fn add_sheet(&mut self) -> usize {
        if self.sheets.is_empty() {
            self.sheets.push(Sheet { name: "シート1".into(), ..Default::default() });
            self.active_sheet = 0;
        }
        let k = self.sheets.len();
        self.sheets.push(Sheet { name: format!("シート{}", k + 1), ..Default::default() });
        self.switch_sheet(k);
        k
    }

    pub fn rename_sheet(&mut self, k: usize, name: &str) {
        if let Some(s) = self.sheets.get_mut(k) {
            s.name = name.to_string();
        }
    }

    /// Deletes sheet `k` with everything on it. False when there is no such sheet or it is the only one.
    /// With one sheet left the schematic is a plain single sheet again.
    pub fn remove_sheet(&mut self, k: usize) -> bool {
        if self.sheets.len() < 2 || k >= self.sheets.len() {
            return false;
        }
        self.forget_sheet_refs(k);
        if k == self.active_sheet {
            self.components.clear();
            self.wires.clear();
            self.labels.clear();
            self.buses.clear();
            self.erc_skip.clear();
            self.ports.clear();
            self.sheets.remove(k);
            self.unpark(k.min(self.sheets.len() - 1));
        } else {
            self.sheets.remove(k);
            if k < self.active_sheet {
                self.active_sheet -= 1;
            }
        }
        if self.sheets.len() == 1 {
            self.sheets.clear();
            self.active_sheet = 0;
        }
        true
    }

    /// The parts and labels of sheet `k` (the one being edited lives in the fields of `self`).
    fn sheet_parts(&self, k: usize) -> (&[Component], &[Label]) {
        if k == self.active_sheet {
            (&self.components, &self.labels)
        } else {
            self.sheets.get(k).map_or((&[][..], &[][..]), |s| (&s.components[..], &s.labels[..]))
        }
    }

    /// The cross references of the sheet being edited (Altium's Cross Reference, 候補 Y3): for each of its net labels, the other
    /// sheets the same net goes on to. Labels are global between the sheets that no symbol uses, and a power symbol of the same name
    /// (VCC, GND) on any sheet is the same net; the labels of a child sheet are a net of each copy, so they have none.
    pub fn label_cross_refs(&self) -> Vec<Vec<usize>> {
        if self.sheets.is_empty() {
            return vec![vec![]; self.labels.len()];
        }
        let children = self.child_sheets();
        if children.contains(&self.active_sheet) {
            return vec![vec![]; self.labels.len()];
        }
        let power_name = |c: &Component| if c.kind == Kind::Ground { "GND".to_string() } else { c.value.clone() };
        self.labels
            .iter()
            .map(|l| {
                (0..self.sheets.len())
                    .filter(|&k| k != self.active_sheet)
                    .filter(|&k| {
                        let (comps, labels) = self.sheet_parts(k);
                        (!children.contains(&k) && labels.iter().any(|o| o.text == l.text)) || comps.iter().any(|c| c.kind.is_power_symbol() && power_name(c) == l.text)
                    })
                    .collect()
            })
            .collect()
    }

    /// The sheets whose symbols use the sheet being edited (where its ports come out): empty for a sheet no symbol uses.
    pub fn port_parents(&self) -> Vec<usize> {
        (0..self.sheets.len()).filter(|&k| k != self.active_sheet && self.sheet_parts(k).0.iter().any(|c| c.sub.as_ref().is_some_and(|r| r.sheet == self.active_sheet))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_sheets() -> Schematic {
        let mut s = Schematic::default();
        let r = s.add(Kind::Resistor, (10, 10), 0);
        let pin = s.components[r].pins()[0].1;
        s.labels.push(Label { pos: pin, text: "X".into() });
        s.add_sheet();
        let r2 = s.add(Kind::Resistor, (10, 10), 0);
        let pin2 = s.components[r2].pins()[0].1;
        s.labels.push(Label { pos: pin2, text: "X".into() });
        s
    }

    #[test]
    fn switching_keeps_each_sheet_and_numbers_stay_unique() {
        let mut s = two_sheets();
        assert_eq!(s.sheet_count(), 2);
        assert_eq!(s.active_sheet, 1);
        assert_eq!(s.components[0].refdes, "R2", "the number continues over the sheets");
        s.switch_sheet(0);
        assert_eq!(s.components.len(), 1);
        assert_eq!(s.components[0].refdes, "R1");
        assert_eq!(s.flat().components.len(), 2);
    }

    /// The prototype tab draws a part as the real one from its value: a part on a sheet not being edited is found too (a resistor
    /// there lost its colour bands whenever another sheet was open).
    #[test]
    fn a_part_is_found_on_any_sheet() {
        let mut s = two_sheets();
        assert_eq!(s.part("R1").map(|c| c.kind), Some(Kind::Resistor), "R1 is on the parked sheet");
        assert!(s.part("R2").is_some());
        assert!(s.part("R3").is_none());
        s.part_mut("R1").unwrap().value = "4.7k".into();
        s.switch_sheet(0);
        assert_eq!(s.components[0].value, "4.7k", "changed where it lives");
        assert_eq!(s.all_parts().count(), 2);
    }

    #[test]
    fn the_same_label_joins_the_nets_of_two_sheets() {
        let s = two_sheets();
        let nets = extract(&s);
        let x = nets.iter().find(|n| n.name == "X").expect("net X");
        assert_eq!(x.pins.len(), 2, "one pin from each sheet: {nets:?}");
    }

    #[test]
    fn findings_come_back_in_the_coordinates_of_their_sheet() {
        let s = two_sheets();
        let ps = erc(&s);
        assert!(ps.iter().any(|p| p.sheet == 0 && p.at.is_some()));
        assert!(ps.iter().any(|p| p.sheet == 1 && p.at.is_some_and(|a| a.0.abs() < 1000)));
    }

    #[test]
    fn a_label_names_the_other_sheets_with_its_net() {
        let mut s = two_sheets();
        s.rename_sheet(0, "電源");
        // sheet 1 is being edited: its X goes on to sheet 0
        assert_eq!(s.label_cross_refs(), vec![vec![0]]);
        // a third sheet with a VCC power symbol, and a label VCC here
        s.labels.push(Label { pos: (40, 40), text: "VCC".into() });
        s.add_sheet();
        let v = s.add(Kind::Power, (5, 5), 0);
        s.components[v].value = "VCC".into();
        s.switch_sheet(1);
        assert_eq!(s.label_cross_refs(), vec![vec![0], vec![2]], "X on sheet 0, VCC as a power symbol on sheet 2");
        s.switch_sheet(0);
        assert_eq!(s.label_cross_refs(), vec![vec![1]]);
        assert!(Schematic::default().label_cross_refs().is_empty(), "one sheet: none");
    }

    #[test]
    fn a_child_sheet_has_its_ports_parents_and_no_label_refs() {
        let mut s = Schematic::default();
        s.add_sheet();
        s.labels.push(Label { pos: (10, 10), text: "MID".into() });
        s.ports.push(SheetPort { pos: (5, 5), name: "IN".into(), dir: PortDir::In });
        s.switch_sheet(0);
        s.labels.push(Label { pos: (60, 60), text: "MID".into() });
        s.add_sheet_symbol(1, (10, 10)).unwrap();
        assert!(s.port_parents().is_empty(), "the top sheet is used by no symbol");
        assert_eq!(s.label_cross_refs(), vec![Vec::<usize>::new()], "MID of the child is a net of each copy, not this one");
        s.switch_sheet(1);
        assert_eq!(s.port_parents(), vec![0]);
        assert_eq!(s.label_cross_refs(), vec![Vec::<usize>::new()]);
    }

    #[test]
    fn deleting_down_to_one_sheet_makes_a_plain_schematic() {
        let mut s = two_sheets();
        assert!(s.remove_sheet(1));
        assert!(s.sheets.is_empty() && s.active_sheet == 0);
        assert_eq!(s.components.len(), 1);
        assert!(!s.remove_sheet(0));
    }

    #[test]
    fn sheets_round_trip_through_json() {
        let mut s = two_sheets();
        s.switch_sheet(0);
        let back: Schematic = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        assert!(!serde_json::to_string(&Schematic::default()).unwrap().contains("sheets"));
    }
}
