//! The user's own series: `*.series.json` files in the library folder, of the same form as the bundled ones (`series.rs`).
//! `use_dir` reads them when the library is read; `series::all`, `by_name` and `member` then know them beside the bundled ones.

use crate::PartDef;
use crate::series::{self, SERIES_SUFFIX, SeriesDef};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The series in use and what is made from them.
#[derive(Default)]
struct Own {
    series: Vec<SeriesDef>,
    parts: Vec<PartDef>,
    index: HashMap<String, (usize, f64)>,
}

/// Kept for good once read (the lists of the screen hold `&'static SeriesDef`, as for the bundled series): a set is only made
/// when the files changed, so what is left behind is a few series a session.
static OWN: RwLock<Option<&'static Own>> = RwLock::new(None);

fn own() -> Option<&'static Own> {
    *OWN.read().unwrap_or_else(|e| e.into_inner())
}

/// The user's series, in the order of their files.
pub fn all() -> &'static [SeriesDef] {
    own().map_or(&[], |o| &o.series)
}

/// Every part of the user's series.
pub fn parts() -> &'static [PartDef] {
    own().map_or(&[], |o| &o.parts)
}

/// The user's series a part belongs to and its value.
pub fn member(name: &str) -> Option<(&'static SeriesDef, f64)> {
    let o = own()?;
    o.index.get(name).map(|&(k, v)| (&o.series[k], v))
}

/// Is it one of the user's series (not a bundled one)?
pub fn is_own(s: &SeriesDef) -> bool {
    all().iter().any(|x| x.series == s.series)
}

/// The series files of a folder and what each holds, sorted by name.
fn files(dir: &Path) -> Vec<(PathBuf, Result<SeriesDef, String>)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(SERIES_SUFFIX)).collect();
    v.sort();
    v.into_iter()
        .map(|p| {
            let s = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| format!("シリーズのファイルとして読めません ({e})")));
            (p, s)
        })
        .collect()
}

/// Reads the series of `dir` and puts them in use; one message per file that cannot be used (the others are).
pub fn use_dir(dir: &Path) -> Vec<String> {
    let mut errors = vec![];
    let mut good: Vec<SeriesDef> = vec![];
    for (path, read) in files(dir) {
        let ok = read.and_then(|s| {
            check(&s)?;
            if good.iter().any(|g| g.series.eq_ignore_ascii_case(&s.series)) {
                return Err(format!("{} という名前のシリーズが、ほかのファイルにもあります", s.series));
            }
            Ok(s)
        });
        match ok {
            Ok(s) => good.push(s),
            Err(e) => errors.push(format!("{}: {e}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())),
        }
    }
    if good != all() {
        let mut index = HashMap::new();
        for (k, s) in good.iter().enumerate() {
            for v in s.values() {
                index.entry(s.part_name(v)).or_insert((k, v));
            }
        }
        // two series that make the same part number: the first file's part
        let mut seen = std::collections::HashSet::new();
        let parts = good.iter().flat_map(|s| s.expand()).filter(|p| seen.insert(p.name.clone())).collect();
        let set: &'static Own = Box::leak(Box::new(Own { series: good, parts, index }));
        *OWN.write().unwrap_or_else(|e| e.into_inner()) = Some(set);
    }
    errors
}

/// Can the series be used? The message says what to change.
pub fn check(s: &SeriesDef) -> Result<(), String> {
    let name = s.series.trim();
    if name.is_empty() {
        return Err("シリーズの名前が空です".into());
    }
    if series::bundled().iter().any(|b| b.series.eq_ignore_ascii_case(name)) {
        return Err(format!("{name} は、同梱のシリーズと同じ名前です。別の名前にしてください"));
    }
    if !s.line.is_empty() && series::bundled().iter().any(|b| b.line == s.line && b.maker == s.maker) {
        return Err(format!("line の「{}」は、同梱の {} のシリーズが使っています。空にするか、別の名前にしてください", s.line, s.maker));
    }
    let v = &s.values;
    if !(v.min.is_finite() && v.max.is_finite() && v.min >= 1e-4 && v.max <= 1e9 && v.max >= v.min) {
        return Err("値の範囲 (min・max) は 0.0001〜1000000000 Ω の中で、min を max 以下にしてください".into());
    }
    if let Some(x) = v.sets.iter().find(|x| !matches!(x.as_str(), "E24" | "E96")) {
        return Err(format!("E 系列の「{x}」は使えません。E24 か E96 にしてください"));
    }
    if s.list.iter().any(|l| !(l.ohms.is_finite() && l.ohms > 0.0) || l.mpn.trim().is_empty()) {
        return Err("list の値は 0 より大きい抵抗値と型番の組にしてください".into());
    }
    let values = s.values();
    let (Some(&first), Some(&last)) = (values.first(), values.last()) else {
        return Err("作れる値がありません。E24 か E96 を選び、値の範囲を広げてください".into());
    };
    if s.list.is_empty() {
        if !s.mpn.contains("{code}") {
            return Err("型番の作り方に {code} (値の符号が入る所) がありません".into());
        }
        if !CODES.iter().any(|c| c.0 == s.code) {
            return Err(format!("値の書き方「{}」はありません。使えるもの: {}", s.code, CODES.map(|c| c.0).join("・")));
        }
        if let Some(x) = values.iter().find(|x| s.code(**x).is_none()) {
            return Err(format!("値の書き方「{}」では {} Ω を書けません。E 系列か値の範囲か書き方を変えてください", s.code, series::ohms_text(*x)));
        }
    }
    let mut names: Vec<String> = values.iter().map(|x| s.part_name(*x)).collect();
    if let Some(n) = names.iter().find(|n| series::bundled_member(n).is_some()) {
        return Err(format!("型番 {n} は、同梱のシリーズにもうあります"));
    }
    names.sort();
    if let Some(w) = names.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("違う値が同じ型番 {} になります。値の書き方を変えてください (E96 は有効数字 3 桁の書き方が要ります)", w[0]));
    }
    if !(s.p_max > 0.0 && s.p_max.is_finite()) || s.bands.iter().any(|b| b.p_max.is_some_and(|p| !(p > 0.0 && p.is_finite()))) {
        return Err("定格電力は 0 より大きい数 [W] にしてください".into());
    }
    if !(s.tolerance_pct >= 0.0 && s.tolerance_pct < 100.0) || !(s.tc_ppm >= 0.0 && s.tc_ppm.is_finite()) || !(s.v_limit >= 0.0 && s.v_limit.is_finite()) {
        return Err("許容差・温度係数・最高電圧は 0 以上の数にしてください".into());
    }
    if !(s.derate_zero_c > s.derate_from_c && s.temp_max_c > s.temp_min_c) {
        return Err("電力を下げ始める温度は 0 W になる温度より低く、使える温度は下限を上限より低くしてください".into());
    }
    if s.fusing.as_ref().is_some_and(|f| f.bands.is_empty() || f.bands.iter().any(|b| b.lower.is_empty() || b.upper.is_empty())) {
        return Err("fusing には、溶断特性の図の点 (upper・lower) が要ります".into());
    }
    for x in [first, last] {
        let p = s.try_part(x)?;
        if let Some(i) = p.validate().into_iter().find(|i| i.error) {
            return Err(format!("{}: {}", p.name, i.message));
        }
        p.footprint().map_err(|e| format!("{}: 部品の形を作れません ({e})", p.name))?;
    }
    Ok(())
}

/// The ways to write a value in a part number: the name in the file, and what 4.7 Ω, 470 Ω, 10 kΩ and 1 MΩ look like.
pub const CODES: [(&str, &str); 6] = [
    ("sig3", "有効数字 3 桁 + 0 の数 (4R70・4700・1002・1004)"),
    ("sig2", "有効数字 2 桁 + 0 の数 (4R7・471・103・105)"),
    ("sig23", "E24 は 2 桁、E96 だけの値は 3 桁 (102・1021)"),
    ("rkm4", "3 桁で、小数点の所に R・K・M (4R70・470R・10K0・1M00)"),
    ("rkmt", "小数点の所に R・K・M、終わりの 0 は省く (4R7・470R・10K・1M)"),
    ("sig3m", "有効数字 3 桁 + 10 の何乗か (4708・4700・1002・1004)"),
];

/// The value whose part number is `mpn` in the series (to try a number from the catalogue).
pub fn value_of(s: &SeriesDef, mpn: &str) -> Option<f64> {
    s.values().into_iter().find(|v| s.part_name(*v).eq_ignore_ascii_case(mpn.trim()))
}

/// Writes the series into the library folder. `was`: the name it had when it was opened (its old file goes when the name changed).
pub fn save(dir: &Path, s: &SeriesDef, was: Option<&str>) -> Result<PathBuf, String> {
    check(s)?;
    let taken = |n: &str| files(dir).iter().any(|(_, x)| x.as_ref().is_ok_and(|x| x.series.eq_ignore_ascii_case(n)));
    if was.is_none_or(|w| !w.eq_ignore_ascii_case(&s.series)) && taken(&s.series) {
        return Err(format!("{} という名前の自分のシリーズが、もうあります", s.series));
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem = crate::file_name(&s.series);
    let path = dir.join(format!("{}{SERIES_SUFFIX}", stem.trim_end_matches(crate::FILE_SUFFIX)));
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    // written beside and then put in place: a write that fails leaves the old file
    let part = path.with_extension("json.new");
    std::fs::write(&part, text + "\n").and_then(|()| std::fs::rename(&part, &path)).map_err(|e| e.to_string())?;
    for (p, x) in files(dir) {
        if p != path && x.is_ok_and(|x| x.series == s.series || was == Some(x.series.as_str())) {
            std::fs::remove_file(p).map_err(|e| e.to_string())?;
        }
    }
    Ok(path)
}

/// Removes the series' file from the library folder; how many files went.
pub fn remove(dir: &Path, name: &str) -> std::io::Result<usize> {
    let mut n = 0;
    for (p, x) in files(dir) {
        if x.is_ok_and(|x| x.series == name) {
            std::fs::remove_file(p)?;
            n += 1;
        }
    }
    Ok(n)
}

/// A new series to start from: the pads, the body and the ratings of `s`; what the data sheet of another maker says anew (the
/// ranges with their own figures, the quality marks, the fusing curves, a list of values) is not carried over.
pub fn based_on(s: &SeriesDef) -> SeriesDef {
    let mut n = s.clone();
    (n.series, n.line, n.datasheet, n.checked) = (String::new(), String::new(), String::new(), String::new());
    (n.bands, n.quality, n.list, n.fusing) = (vec![], vec![], vec![], None);
    if !s.list.is_empty() {
        n.values = series::ValueRange { sets: vec!["E24".into()], min: 1.0, max: 1e6 };
    }
    if !n.mpn.contains("{code}") {
        n.mpn = "{code}".into();
    }
    if !CODES.iter().any(|c| c.0 == n.code) {
        n.code = "sig3".into();
    }
    n.land = format!("{} と同じ。{}", s.series, s.land);
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mine() -> SeriesDef {
        let mut s = based_on(series::by_name("RT0603").unwrap());
        s.series = "MY-0603".into();
        s.maker = "Acme".into();
        s.mpn = "MY06{code}X".into();
        s.code = "sig3".into();
        s
    }

    #[test]
    fn a_series_is_checked_before_it_is_used() {
        assert_eq!(check(&mine()), Ok(()));
        let bad = |f: &dyn Fn(&mut SeriesDef), word: &str| {
            let mut s = mine();
            f(&mut s);
            let e = check(&s).unwrap_err();
            assert!(e.contains(word), "{e}");
        };
        bad(&|s| s.series = "erj-3ekf".into(), "同梱");
        bad(&|s| s.mpn = "MY06".into(), "{code}");
        bad(&|s| s.code = "sig9".into(), "値の書き方");
        bad(&|s| s.code = "sig2".into(), "書けません");
        bad(&|s| s.values.sets.clear(), "作れる値");
        bad(&|s| s.values.min = 0.0, "範囲");
        bad(&|s| s.values.sets.push("E12".into()), "E12");
        bad(&|s| s.p_max = 0.0, "定格電力");
        bad(&|s| s.derate_from_c = 200.0, "温度");
        bad(&|s| s.mpn = "RT0603BRD07{code}L".into(), "もうあります");
    }

    /// Every bundled series can be the start of a new one.
    #[test]
    fn every_bundled_series_can_be_the_start_of_ones_own() {
        for b in series::bundled() {
            let mut s = based_on(b);
            s.series = "MINE".into();
            s.mpn = format!("MINE-{}", if b.list.is_empty() { "{code}" } else { "X{code}" });
            assert_eq!(check(&s), Ok(()), "{}", b.series);
        }
    }

    #[test]
    fn a_saved_series_is_read_again_renamed_and_removed() {
        let dir = std::env::temp_dir().join(format!("ccad-own-series-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = mine();
        let first = save(&dir, &s, None).unwrap();
        assert!(first.ends_with("MY-0603.series.json"));
        assert!(save(&dir, &s, None).unwrap_err().contains("もうあります"));
        s.series = "MY/0603B".into();
        let second = save(&dir, &s, Some("MY-0603")).unwrap();
        assert!(!first.exists() && second.exists());
        std::fs::write(dir.join("bad.series.json"), "{").unwrap();
        // the only test of this program that puts a folder with series in use
        let errors = use_dir(&dir);
        assert!(errors.len() == 1 && errors[0].starts_with("bad.series.json"), "{errors:?}");
        let found = files(&dir);
        assert_eq!(found.iter().filter(|f| f.1.is_ok()).count(), 1);
        assert_eq!(value_of(&s, "my061002x"), Some(1e4));
        assert_eq!(value_of(&s, "MY06ZZZ"), None);
        assert_eq!(remove(&dir, "MY/0603B").unwrap(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
