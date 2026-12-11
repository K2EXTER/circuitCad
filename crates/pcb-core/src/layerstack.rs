//! The board's layer stack, layer by layer: each copper layer's thickness and whether it is a plane (a ground or supply pour the
//! tracks next to it run over), and each insulating layer between two copper layers (core or prepreg) with its thickness and εr.
//! It is what a maker's stack-up page lists.
//!
//! The field solver takes from it, for a track on a layer, the planes it runs over and the material between (`stackup_for`):
//! on an outer layer the nearest plane under it (a microstrip), on an inner layer the nearest plane on each side, which need not
//! be the same distance away (an offset stripline, the material above and below each its own). Layers between the track and its
//! plane count in the distance, and their insulation in the εr by thickness. The heat map takes the copper of each layer and the
//! real distances between them (`thermal`).
//!
//! Without a table (`Board.layer_stack` empty) the board is the simple `Stackup`: one εr, the outer layer's height, the inner
//! planes' gap.

use crate::impedance::{Kind, Stackup};
use crate::model::Side;

/// One copper layer.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CopperLayer {
    /// Finished thickness (µm): 35 for 1 oz on an outer layer (with the plating), about 17.5 for ½ oz on an inner one.
    pub um: f64,
    /// A plane (a ground or supply pour over the whole board): tracks on the layers next to it take it as their reference.
    #[serde(default)]
    pub plane: bool,
}

/// One insulating layer between two copper layers.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Dielectric {
    /// Thickness (mm).
    pub mm: f64,
    /// Relative permittivity (FR-4 4.2 to 4.7).
    pub er: f64,
    /// Prepreg (the glue sheet pressed between cores) rather than a core: only a name; both are FR-4 here.
    #[serde(default)]
    pub prepreg: bool,
}

/// The stack from the top: `copper[0]` is the top layer, `dielectric[i]` lies between `copper[i]` and `copper[i + 1]`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LayerStack {
    pub copper: Vec<CopperLayer>,
    pub dielectric: Vec<Dielectric>,
}

/// Prepreg and core εr of the usual FR-4 (7628 prepreg; the makers list 4.4 and 4.6 or so).
const ER_PREPREG: f64 = 4.4;
const ER_CORE: f64 = 4.6;

impl LayerStack {
    /// A usual 1.6 mm board of `n` copper layers (2, 4, 6 ...): 1 oz outside and ½ oz inside, a thin prepreg (0.2 mm) under each
    /// outer layer, the planes next to the outer layers (In1 and the last inner layer), cores and prepregs sharing the rest.
    /// Only an example: the maker's page has the real one.
    pub fn typical(n: usize) -> Self {
        let n = n.max(2);
        if n == 2 {
            let base = Stackup::default();
            return Self { copper: vec![CopperLayer { um: base.copper_um, plane: false }; 2], dielectric: vec![Dielectric { mm: base.height, er: base.er, prepreg: false }] };
        }
        let copper: Vec<CopperLayer> = (0..n).map(|i| CopperLayer { um: if i == 0 || i == n - 1 { 35.0 } else { 17.5 }, plane: i == 1 || i == n - 2 }).collect();
        let cu_mm: f64 = copper.iter().map(|c| c.um / 1000.0).sum();
        let outer = 0.2;
        let inner_gaps = n - 3;
        let each = ((1.6 - cu_mm - 2.0 * outer) / inner_gaps as f64).max(0.05);
        let mut dielectric = vec![Dielectric { mm: outer, er: ER_PREPREG, prepreg: true }];
        // the inner ones alternate core, prepreg, core ... (a core under In1)
        dielectric.extend((0..inner_gaps).map(|k| if k % 2 == 0 { Dielectric { mm: each, er: ER_CORE, prepreg: false } } else { Dielectric { mm: each, er: ER_PREPREG, prepreg: true } }));
        dielectric.push(Dielectric { mm: outer, er: ER_PREPREG, prepreg: true });
        Self { copper, dielectric }
    }

    /// Whether the table fits a board of `n` copper layers (a table left from another layer count is not used).
    pub fn fits(&self, n: usize) -> bool {
        self.copper.len() == n && self.dielectric.len() + 1 == n && self.copper.iter().all(|c| c.um > 0.0) && self.dielectric.iter().all(|d| d.mm > 0.0 && d.er >= 1.0)
    }

    /// The whole thickness (mm), copper included.
    pub fn total_mm(&self) -> f64 {
        self.copper.iter().map(|c| c.um / 1000.0).sum::<f64>() + self.dielectric.iter().map(|d| d.mm).sum::<f64>()
    }

    /// The top and bottom face of each copper layer (mm down from the top of the board).
    pub fn faces(&self) -> Vec<(f64, f64)> {
        let mut z = 0.0;
        let mut out = vec![];
        for (i, c) in self.copper.iter().enumerate() {
            let top = z;
            z += c.um / 1000.0;
            out.push((top, z));
            if let Some(d) = self.dielectric.get(i) {
                z += d.mm;
            }
        }
        out
    }

    /// The reference of copper layer `l` on one side (`up`: towards the top): the nearest plane there, or the nearest copper layer
    /// when there is no plane on that side; `None` past an outer layer.
    pub fn reference(&self, l: usize, up: bool) -> Option<usize> {
        let others: Vec<usize> = if up { (0..l).rev().collect() } else { (l + 1..self.copper.len()).collect() };
        others.iter().copied().find(|&j| self.copper[j].plane).or(others.first().copied())
    }

    /// Distance (mm) between the facing faces of copper layers `a` < `b`, and the εr of the insulation between them by thickness.
    fn between(&self, a: usize, b: usize) -> (f64, f64) {
        let f = self.faces();
        let dist = f[b].0 - f[a].1;
        let (mut t, mut te) = (0.0, 0.0);
        for d in &self.dielectric[a..b] {
            t += d.mm;
            te += d.mm * d.er;
        }
        (dist, if t > 0.0 { te / t } else { 1.0 })
    }

    /// What a track on copper layer `l` runs over, as the solver's `Stackup` (etch and mask from `base`): an outer layer over the
    /// plane under it, an inner one between a plane on each side. `None` when `l` is not a layer or a one-layer stack.
    pub fn stackup_for(&self, base: &Stackup, l: usize) -> Option<(Kind, Stackup)> {
        if l >= self.copper.len() || self.copper.len() < 2 {
            return None;
        }
        let t = self.copper[l].um;
        match (self.reference(l, true), self.reference(l, false)) {
            (Some(a), Some(b)) => {
                let (above, er_above) = self.between(a, l);
                let (below, er_below) = self.between(l, b);
                Some((Kind::Stripline, Stackup { er: er_below, er_above, plane_gap: above + t / 1000.0 + below, strip_below: below, copper_um: t, ..*base }))
            }
            (Some(r), None) => {
                let (h, er) = self.between(r, l);
                Some((Kind::Microstrip, Stackup { er, height: h, copper_um: t, ..*base }))
            }
            (None, Some(r)) => {
                let (h, er) = self.between(l, r);
                Some((Kind::Microstrip, Stackup { er, height: h, copper_um: t, ..*base }))
            }
            (None, None) => None,
        }
    }
}

/// The index of `side` among the copper layers (`Top` 0, `Inner(n)` n, `Bottom` last).
pub fn layer_index(side: Side, inner_layers: u8) -> usize {
    match side {
        Side::Top => 0,
        Side::Inner(n) => n as usize,
        Side::Bottom => inner_layers as usize + 1,
    }
}

impl crate::model::Board {
    /// The layer table when it fits the board's layer count.
    pub fn layer_table(&self) -> Option<&LayerStack> {
        self.layer_stack.as_ref().filter(|t| t.fits(self.inner_layers as usize + 2))
    }

    /// What a track on `side` runs over: from the layer table when there is one, else the simple `stackup` (an inner layer between
    /// two planes, the track in the middle).
    pub fn stackup_on(&self, side: Side) -> (Kind, Stackup) {
        self.layer_table().and_then(|t| t.stackup_for(&self.stackup, layer_index(side, self.inner_layers))).unwrap_or((Kind::of(side), self.stackup))
    }

    /// The board's thickness (mm): the table's, or 1.6.
    pub fn thickness_mm(&self) -> f64 {
        self.layer_table().map_or(1.6, |t| t.total_mm())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typical_stack_is_1_6_mm_with_planes_next_to_the_outer_layers() {
        for n in [2usize, 4, 6, 8] {
            let s = LayerStack::typical(n);
            assert!(s.fits(n), "{n}");
            assert!((s.total_mm() - 1.6).abs() < 0.03, "{n}: {}", s.total_mm());
        }
        let s = LayerStack::typical(6);
        assert_eq!(s.copper.iter().map(|c| c.plane).collect::<Vec<_>>(), [false, true, false, false, true, false]);
    }

    #[test]
    fn a_track_finds_its_planes() {
        let base = Stackup::default();
        let s = LayerStack::typical(6);
        // the top layer over In1, 0.2 mm of prepreg
        let (k, top) = s.stackup_for(&base, 0).unwrap();
        assert_eq!(k, Kind::Microstrip);
        assert!((top.height - 0.2).abs() < 1e-9 && (top.er - ER_PREPREG).abs() < 1e-9, "{top:?}");
        // In2 between In1 (next to it) and In4 (past the signal layer In3): not in the middle
        let (k, in2) = s.stackup_for(&base, 2).unwrap();
        assert_eq!(k, Kind::Stripline);
        assert!(in2.strip_below > 2.0 * (in2.plane_gap - in2.strip_below - in2.copper_um / 1000.0), "{in2:?}");
        // a two-layer board: the other side is the reference
        let (k, two) = LayerStack::typical(2).stackup_for(&base, 1).unwrap();
        assert_eq!(k, Kind::Microstrip);
        assert!((two.height - base.height).abs() < 1e-9);
    }
}
