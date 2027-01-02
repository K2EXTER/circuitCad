//! The perfboards sold as they are (Akizuki's types A to D and the 45 mm square): how many holes they really have, which holes of the
//! grid are left out and where the mounting holes are. The numbers are counted on the shop's dimension drawings, and every total
//! agrees with the count printed there.

use super::{At, StripLayout, StripOptions};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const PITCH: f32 = 2.54;

/// How far from a mounting hole's middle a lead's hole must be to clear a spacer or a screw's head: half of 6 mm, the pad's half and
/// a little room.
const SPACER_MM: f32 = 4.3;

/// A perfboard sold as it is, laid with its long side across.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stock {
    #[serde(rename = "akizuki-a")]
    A,
    #[serde(rename = "akizuki-b")]
    B,
    #[serde(rename = "akizuki-c")]
    C,
    #[serde(rename = "akizuki-c-jp")]
    CJapan,
    #[serde(rename = "akizuki-d")]
    D,
    #[serde(rename = "akizuki-d4")]
    D4,
    #[serde(rename = "akizuki-45")]
    Square45,
}

struct Data {
    key: &'static str,
    name: &'static str,
    mm: (f32, f32),
    holes: (u16, u16),
    /// The holes left out of the grid and the mounting holes' middles (mm from the corner) in the top left quarter: the other three
    /// are its mirror images.
    missing: &'static [At],
    mounts: &'static [(f32, f32)],
}

impl Stock {
    pub const ALL: [Stock; 7] = [Stock::A, Stock::B, Stock::C, Stock::CJapan, Stock::D, Stock::D4, Stock::Square45];

    fn data(self) -> Data {
        const CORNER: &[At] = &[(0, 0), (0, 1), (1, 0)];
        const IN_3: &[(f32, f32)] = &[(3.0, 3.0)];
        let d = |key, name, mm, holes, missing, mounts| Data { key, name, mm, holes, missing, mounts };
        match self {
            // [117830], [104708]: 2200 holes
            Stock::A => d("akizuki-a", "秋月 A タイプ", (155.0, 114.0), (55, 40), &[], &[(5.0, 5.0)]),
            // [103232], [100518]: 960 holes
            Stock::B => d("akizuki-b", "秋月 B タイプ", (95.0, 72.0), (36, 27), CORNER, IN_3),
            // [100189], [100517]: 447 holes
            Stock::C => d("akizuki-c", "秋月 C タイプ", (72.0, 47.5), (27, 17), CORNER, IN_3),
            // [103231], [103229]: 375 holes
            Stock::CJapan => d("akizuki-c-jp", "秋月 C タイプ (日本製)", (72.0, 47.0), (25, 15), &[], IN_3),
            // [111960], [108241]: 234 holes, a mounting hole in the middle of each short side
            Stock::D => d("akizuki-d", "秋月 D タイプ (2 穴)", (47.0, 36.0), (17, 14), &[(6, 0)], &[(2.5, 18.0)]),
            // [131476]: 228 holes
            Stock::D4 => d("akizuki-d4", "秋月 D タイプ (4 穴)", (47.0, 36.0), (18, 14), &[(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (2, 0)], IN_3),
            // [112474]: 240 holes
            Stock::Square45 => d("akizuki-45", "秋月 45 mm 角", (45.0, 45.0), (16, 16), &[(0, 0), (0, 1), (1, 0), (1, 1)], &[(5.0, 5.0)]),
        }
    }

    /// The word for files and the command line.
    pub fn key(self) -> &'static str {
        self.data().key
    }

    pub fn from_key(key: &str) -> Option<Stock> {
        Stock::ALL.into_iter().find(|s| s.key().eq_ignore_ascii_case(key))
    }

    /// The name on screen (Japanese, a key of the translations).
    pub fn name(self) -> &'static str {
        self.data().name
    }

    /// Width × height in mm.
    pub fn mm(self) -> (f32, f32) {
        self.data().mm
    }

    /// Columns × rows of the grid, the holes left out counted.
    pub fn holes(self) -> (u16, u16) {
        self.data().holes
    }

    /// The places of the grid with no hole (the mounting holes are there).
    pub fn missing(self) -> BTreeSet<At> {
        let Data { holes: (cols, rows), missing, .. } = self.data();
        missing.iter().flat_map(|&(r, c)| [(r, c), (rows - 1 - r, c), (r, cols - 1 - c), (rows - 1 - r, cols - 1 - c)]).collect()
    }

    /// How many holes it has for leads.
    pub fn count(self) -> usize {
        let (cols, rows) = self.holes();
        cols as usize * rows as usize - self.missing().len()
    }

    /// From the board's edge to the first column and to the first row, in holes' pitches (the grid is in the middle of the board).
    pub fn margin(self) -> (f32, f32) {
        let ((w, h), (cols, rows)) = (self.mm(), self.holes());
        ((w / PITCH - (cols - 1) as f32) / 2.0, (h / PITCH - (rows - 1) as f32) / 2.0)
    }

    /// The mounting holes' middles as (row, column) on the grid, between its holes.
    pub fn mounts(self) -> Vec<(f32, f32)> {
        let Data { mm: (w, h), mounts, .. } = self.data();
        let (mx, my) = self.margin();
        let mut v: Vec<(f32, f32)> = vec![];
        for &(x, y) in mounts {
            for p in [(x, y), (w - x, y), (x, h - y), (w - x, h - y)].map(|(x, y)| (y / PITCH - my, x / PITCH - mx)) {
                if !v.iter().any(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs() < 0.01) {
                    v.push(p);
                }
            }
        }
        v
    }

    /// The holes under a spacer or a screw's head on the mounting holes.
    fn under_spacers(self) -> BTreeSet<At> {
        let (cols, rows) = self.holes();
        let mounts = self.mounts();
        let near = |r: u16, c: u16| mounts.iter().any(|m| (m.0 - r as f32).hypot(m.1 - c as f32) * PITCH < SPACER_MM);
        (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))).filter(|a| near(a.0, a.1)).collect()
    }

    pub(super) fn keepout(self, spacers: bool) -> BTreeSet<At> {
        let mut out = self.missing();
        if spacers {
            out.extend(self.under_spacers());
        }
        out
    }
}

impl StripLayout {
    /// The layout on the whole of a board sold as it is, to draw or to print: as wide and high as the board at least, and `keepout` the
    /// places with no hole, which the print leaves out (none for any other board: each place has its hole).
    pub fn on_stock(mut self, stock: Option<Stock>) -> StripLayout {
        if let Some((cols, rows)) = stock.map(Stock::holes) {
            (self.cols, self.rows) = (self.cols.max(cols), self.rows.max(rows));
        }
        self.keepout = stock.map(Stock::missing).unwrap_or_default();
        self
    }
}

/// About how many holes a board `mm` long has along that side: the first and the last at least 2.5 mm from the edge, as on the boards
/// sold (a bare strip is left along the edges).
pub fn holes_along(mm: f32) -> u16 {
    (((mm - 5.0) / PITCH).floor().max(0.0)) as u16 + 1
}

impl StripOptions {
    /// The options for a board of this size in mm (None: as big as the layout takes), or one sold as it is (its size goes first).
    pub fn for_board(size: Option<(f32, f32)>, stock: Option<Stock>, mount_holes: bool) -> StripOptions {
        let holes = stock.map(Stock::holes).or(size.map(|(w, h)| (holes_along(w), holes_along(h))));
        StripOptions { cols: holes.map(|h| h.0), rows: holes.map(|h| h.1), mount_holes, stock, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The holes of each board sold add up to the count printed on its drawing, no hole for a lead lies on a mounting hole, and the
    /// options keep the left-out places free (and the spacers' when asked).
    #[test]
    fn the_boards_have_the_holes_printed_on_their_drawings() {
        for (s, n) in Stock::ALL.into_iter().zip([2200, 960, 447, 375, 234, 228, 240]) {
            assert_eq!(s.count(), n, "{s:?}");
            assert_eq!(Stock::from_key(s.key()), Some(s));
            assert_eq!(serde_json::to_value(s).unwrap(), s.key());
            let (mx, my) = s.margin();
            assert!(mx * PITCH > 1.4 && my * PITCH > 1.4, "{s:?}: the grid is on the board");
            assert_eq!(s.mounts().len(), if s == Stock::D { 2 } else { 4 });
            let missing = s.missing();
            let (cols, rows) = s.holes();
            for a in (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))).filter(|a| !missing.contains(a)) {
                let d = s.mounts().iter().map(|m| (m.0 - a.0 as f32).hypot(m.1 - a.1 as f32) * PITCH).fold(f32::MAX, f32::min);
                assert!(d > 1.6 + 0.5, "{s:?}: {a:?} is {d} mm from a mounting hole");
            }
            let plain = StripOptions::for_board(Some(s.mm()), Some(s), false);
            assert_eq!((plain.cols, plain.rows, plain.keepout()), (Some(cols), Some(rows), missing.clone()));
            assert!(StripOptions { mount_holes: true, ..plain }.keepout().is_superset(&missing));
        }
        assert!(Stock::C.keepout(true).contains(&(1, 1)) && !Stock::C.keepout(true).contains(&(0, 2)));
    }

    /// Printed, a board sold as it is has all its holes and none where it has none.
    #[test]
    fn the_print_shows_the_boards_own_holes() {
        let s = crate::Schematic::default();
        let print = |stock| crate::strip_print::strip_print_svg(&s, &StripLayout { perf: true, cols: 27, rows: 17, ..Default::default() }.on_stock(stock), crate::strip_print::Face::Parts, true, "t").matches("<circle").count();
        assert_eq!(print(None) - print(Some(Stock::C)), 12);
    }

    /// A size typed in mm gives no more holes than the boards of that size have (type A leaves wider edges; the 4-hole type D has
    /// one more).
    #[test]
    fn a_size_in_mm_leaves_the_edges() {
        for s in [Stock::B, Stock::C, Stock::Square45] {
            assert_eq!((holes_along(s.mm().0), holes_along(s.mm().1)), s.holes(), "{s:?}");
        }
        assert_eq!(holes_along(1.0), 1);
    }
}
