//! Series made from a maker's table whose part numbers differ in one rated value, shown in the parts list as one row with one
//! drum on the part's card: the resettable fuses by hold current (`ptc.rs`) and the TVS diodes by stand-off voltage
//! (`tvs.rs`). Each table module makes its families; this one gathers them so the parts list handles every such series
//! the same way (a new kind of table adds itself to `families` and nothing in the app changes).

/// One part number of a family, as the drum lists it.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Member {
    pub name: String,
    /// The value the drum is ordered by (a hold current in A, a stand-off voltage in V).
    pub key: f64,
    /// The drum's row: "500 mA 16V", "12 V (クランプ 19.9 V)".
    pub label: String,
}

/// A bundled series as one row of the parts list.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub maker: String,
    /// The family's name, unique among the families: "0ZCJ", "SMAJ…A".
    pub series: String,
    /// What the parts are: "復帰形ヒューズ (ポリマー PTC)", "TVS ダイオード (片方向、400 W)".
    pub kind: String,
    /// The package: "1206 (3216)", "SMA (DO-214AC)".
    pub size: String,
    /// The part shown for the series until another is picked.
    pub default: String,
    /// By `key`, then as the table module orders them.
    pub members: Vec<Member>,
    /// The drum's title on the card: "保持電流と最大電圧".
    pub drum: &'static str,
    /// The drum's tooltip: what the value means and how to choose it.
    pub drum_tip: &'static str,
    /// The span of the drum for the row's tooltip: "保持電流 (80 mA〜5 A)".
    pub range: String,
    /// More words the search finds the family by ("PTC ポリスイッチ", "TVS サージ 電源の入口").
    pub search: &'static str,
}

/// Every bundled family (made once).
pub fn families() -> &'static [Family] {
    static FAMILIES: std::sync::OnceLock<Vec<Family>> = std::sync::OnceLock::new();
    FAMILIES.get_or_init(|| crate::ptc::families().into_iter().chain(crate::varistor::families()).chain(crate::rarray::families()).chain(crate::edlc::families()).chain(crate::tvs::families()).chain(crate::schottky::families()).chain(crate::mosfet::families()).chain(crate::fitfam::families()).chain(crate::headers::families()).chain(crate::shop_parts::families()).collect())
}

/// The family and member a part name belongs to.
pub fn member(name: &str) -> Option<(&'static Family, &'static Member)> {
    static INDEX: std::sync::OnceLock<std::collections::HashMap<String, (usize, usize)>> = std::sync::OnceLock::new();
    let index = INDEX.get_or_init(|| families().iter().enumerate().flat_map(|(f, x)| x.members.iter().enumerate().map(move |(m, y)| (y.name.clone(), (f, m)))).collect());
    let &(f, m) = index.get(name)?;
    Some((&families()[f], &families()[f].members[m]))
}

/// The members in drum order with their labels, a label that two members share made distinct by `twin` (the
/// other thing that tells them apart), and the default: the member in the middle.
pub fn order(mut members: Vec<(Member, String)>) -> (Vec<Member>, String) {
    members.sort_by(|a, b| a.0.key.total_cmp(&b.0.key));
    let labels: Vec<String> = members.iter().map(|(m, _)| m.label.clone()).collect();
    let out: Vec<Member> = members
        .into_iter()
        .map(|(mut m, twin)| {
            if labels.iter().filter(|l| **l == m.label).count() > 1 {
                m.label = format!("{} {twin}", m.label);
            }
            m
        })
        .collect();
    let default = out.get(out.len() / 2).map(|m| m.name.clone()).unwrap_or_default();
    (out, default)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every family's drum rows read apart, are in order, and its default is one of them; the families' names do not repeat
    /// (the parts list keys its rows by them).
    #[test]
    fn every_family_is_one_row_with_a_drum_that_reads_apart() {
        let mut names = std::collections::HashSet::new();
        for f in families() {
            assert!(names.insert(f.series.as_str()), "{} twice", f.series);
            let labels: std::collections::HashSet<&str> = f.members.iter().map(|m| m.label.as_str()).collect();
            assert_eq!(labels.len(), f.members.len(), "{}: two rows read the same", f.series);
            assert!(f.members.windows(2).all(|w| w[0].key <= w[1].key), "{}", f.series);
            assert!(member(&f.default).is_some(), "{}", f.series);
            assert!(!f.drum.is_empty() && !f.range.is_empty(), "{}", f.series);
        }
    }
}
