//! Thermal EMF (candidate N5): where two different metals meet (a copper pad and the solder, the solder and a part's lead), a
//! difference of temperature makes a small voltage, a few µV per kelvin. A measurement of µV (a milliohm meter's sense lines, a
//! thermocouple's amplifier, a precise bridge) reads it as if it were the signal. In the loop of the two sense nets, every part that
//! touches both has a junction on each: when its pad on one net is warmer than its pad on the other (a hot part nearby on one side),
//! the two junctions no longer cancel. From the board's heat map (`thermal::thermal_map`), each such part's temperature difference
//! between its pads on the two nets, times the Seebeck coefficient of the pair of metals, is its EMF; the sum of their sizes is the
//! worst the loop can give (their signs depend on the metals and the way round the loop).

use crate::model::{Board, Side};
use crate::thermal::ThermalMap;

/// Copper against tin solder (SAC or tin-lead): about 1–3 µV/K; the higher end, to be on the safe side.
pub const SEEBECK_CU_SOLDER: f64 = 3e-6;
/// Copper against Kovar or alloy 42 (the leads of some ICs and glass parts): about 40 µV/K.
pub const SEEBECK_CU_KOVAR: f64 = 40e-6;

/// The usual pairs of metals: (name, V/K, what it is).
pub const SEEBECK_PAIRS: [(&str, f64, &str); 3] = [
    ("銅とはんだ", SEEBECK_CU_SOLDER, "銅のパッドと、はんだ (鉛フリーも鉛入りも)。ふつうの面実装の部品とリード部品の銅のリード"),
    ("銅とコバール", SEEBECK_CU_KOVAR, "銅と、コバール・42 アロイのリード (一部の IC の足、ガラス封止のダイオード・リードスイッチ)。銅とはんだの 10 倍以上"),
    ("銅とマンガニン", 2e-6, "銅と、電流検出の抵抗の抵抗体 (マンガニン)。端子の 2 か所の温度差で出ます"),
];

/// One part on both sense nets.
#[derive(Clone, Debug, PartialEq)]
pub struct EmfPart {
    pub refdes: String,
    /// The mean temperature (°C) of its pads on the first net and on the second.
    pub t_a: f64,
    pub t_b: f64,
    /// The thermal EMF (V) of its two junctions: Seebeck × (t_a − t_b).
    pub emf: f64,
}

/// The check of a pair of sense nets.
#[derive(Clone, Debug, PartialEq)]
pub struct EmfCheck {
    pub net_a: String,
    pub net_b: String,
    pub seebeck: f64,
    /// The parts on both nets, the largest EMF first.
    pub parts: Vec<EmfPart>,
    /// The worst the loop can give (V): the sum of the parts' EMF sizes.
    pub worst: f64,
}

impl EmfCheck {
    /// "R5: 0.42 K → 1.3 µV" lines, then the worst.
    pub fn lines(&self) -> Vec<String> {
        let mut v: Vec<String> = self.parts.iter().map(|p| format!("{}: {:.2} K → {:.2} µV", p.refdes, p.t_a - p.t_b, p.emf * 1e6)).collect();
        v.push(format!("合わせて最大 {:.2} µV", self.worst * 1e6));
        v
    }
}

/// The temperature (°C) of a pad on the map: its own layer, or the mean of the layers for a hole through the board.
fn pad_temp(map: &ThermalMap, side: Side, through: bool, p: crate::model::Point) -> Option<f64> {
    if !through && let Some(t) = map.at(side, p) {
        return Some(t);
    }
    let v: Vec<f64> = map.layers.iter().filter_map(|s| map.at(*s, p)).collect();
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

/// The thermal EMF in the loop of the nets `a` and `b` on the heat `map` of `board`, with the metals' Seebeck coefficient (V/K).
pub fn thermal_emf(board: &Board, map: &ThermalMap, a: &str, b: &str, seebeck: f64) -> Result<EmfCheck, String> {
    let has = |n: &str| board.pads.iter().any(|p| p.net.eq_ignore_ascii_case(n));
    for n in [a, b] {
        if !has(n) {
            return Err(format!("ネット「{n}」のパッドが基板にありません。測る 2 本の線 (検出の線) のネットの名前を確かめてください"));
        }
    }
    if a.eq_ignore_ascii_case(b) {
        return Err("2 本の線に、違うネットを選んでください (熱起電力は、2 本の線の接点の温度差で出ます)".into());
    }
    let mut parts: Vec<EmfPart> = vec![];
    let mut names: Vec<&str> = board.pads.iter().map(|p| p.refdes.as_str()).collect();
    names.sort();
    names.dedup();
    for r in names {
        let mean = |net: &str| -> Option<f64> {
            let v: Vec<f64> = board.pads.iter().filter(|p| p.refdes == r && p.net.eq_ignore_ascii_case(net)).filter_map(|p| pad_temp(map, p.side, p.drill.is_some(), p.pos)).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        if let (Some(t_a), Some(t_b)) = (mean(a), mean(b)) {
            parts.push(EmfPart { refdes: r.to_string(), t_a, t_b, emf: seebeck * (t_a - t_b) });
        }
    }
    if parts.is_empty() {
        return Err(format!("「{a}」と「{b}」の両方につながった部品がありません。測る 2 本の線のネットを選んでください (例: 電流検出の抵抗の両端の検出の線)"));
    }
    parts.sort_by(|x, y| y.emf.abs().total_cmp(&x.emf.abs()));
    let worst = parts.iter().map(|p| p.emf.abs()).sum();
    Ok(EmfCheck { net_a: a.to_string(), net_b: b.to_string(), seebeck, parts, worst })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Point;
    use crate::model::{Pad, PadShape};
    use crate::thermal::{thermal_map, HeatSource, ThermalSpec};

    /// A shunt RS1 (S+ / S−) and an amplifier U1 reading it, with a hot resistor RH beside the S+ end only: RS1's S+ pad gets warmer
    /// than its S− pad, so the loop gives an EMF; with RH far away it nearly vanishes.
    fn board(hot_x: f64) -> Board {
        let mut b = Board::new("t", 60.0, 30.0);
        let mut pad = |r: &str, pin: &str, net: &str, x: f64, y: f64| {
            let mut p = Pad::new(Point::new(x, y), PadShape::Rect { w: 1.5, h: 1.5 }, None, Side::Top);
            (p.refdes, p.pin, p.net) = (r.into(), pin.into(), net.into());
            b.pads.push(p);
        };
        pad("RS1", "1", "S+", 10.0, 15.0);
        pad("RS1", "2", "S-", 20.0, 15.0);
        pad("U1", "3", "S+", 40.0, 14.0);
        pad("U1", "2", "S-", 40.0, 16.0);
        pad("RH", "1", "VCC", hot_x, 15.0);
        pad("RH", "2", "GND", hot_x, 17.0);
        b
    }

    #[test]
    fn a_hot_part_on_one_side_gives_an_emf() {
        let spec = ThermalSpec { cell_mm: 1.0, ..Default::default() };
        let src = [HeatSource::new("RH", 0.5, 0.0, 0.0, 0.0)];
        let near = board(6.0);
        let m = thermal_map(&near, &src, 35.0, &spec).unwrap();
        let c = thermal_emf(&near, &m, "S+", "S-", SEEBECK_CU_SOLDER).unwrap();
        let rs = c.parts.iter().find(|p| p.refdes == "RS1").unwrap();
        assert!(rs.t_a > rs.t_b + 0.5, "{rs:?}");
        assert!(c.worst > 1.5e-6, "{c:?}");
        assert_eq!(c.parts.len(), 2, "RS1 and U1, not RH");
        // the hot part far from both ends (beyond U1's far side, but not nearer one sense net): much less
        let far = board(58.0);
        let m = thermal_map(&far, &src, 35.0, &spec).unwrap();
        let c2 = thermal_emf(&far, &m, "S+", "S-", SEEBECK_CU_SOLDER).unwrap();
        assert!(c2.worst < 0.3 * c.worst, "{} vs {}", c2.worst, c.worst);
        assert!(thermal_emf(&far, &m, "S+", "NOPE", SEEBECK_CU_SOLDER).is_err());
        assert!(thermal_emf(&far, &m, "S+", "VCC", SEEBECK_CU_SOLDER).is_err(), "no part on both");
    }
}
