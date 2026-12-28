//! The parts placed on a schematic kept up with the library (candidate Y1): a placed part carries a copy of its library part
//! (`CustomSymbol`: the pins, the model, the ratings, the shops' numbers ...), so a model made or corrected in the library later
//! does not reach the schematics drawn before. Here the copies are compared with the library as it is now, and brought up to date
//! on request: the part stays where it is (place, turn, reference, value, unit). The library's pins and its symbol shape are taken
//! only where every wire stays on its pin; else the copy keeps its own (such a part is listed to be placed again by hand), and a
//! copy from which nothing more can be taken is not listed (`refresh_checked`).

use crate::PartDef;
use sch_core::{Component, CustomSymbol, Schematic};

/// A placed part whose copy differs from its library part.
#[derive(Clone, Debug, PartialEq)]
pub struct Stale {
    pub refdes: String,
    /// The library part's name.
    pub part: String,
    /// What differs, in words ("モデル", "定格" ...); the pins and the footprint by name too.
    pub changes: Vec<&'static str>,
    /// The library draws this unit's pins otherwise than the copy: updating keeps the copy's pins where wires end on them.
    pub pins_differ: bool,
}

/// The library part a placed part was made from: the same name, the same footprint first.
fn source<'a>(c: &Component, lib: &'a [PartDef]) -> Option<&'a PartDef> {
    let sym = c.custom.as_ref()?;
    let named: Vec<&PartDef> = lib.iter().filter(|p| p.name == sym.name).collect();
    named.iter().copied().find(|p| p.footprint_name() == c.footprint).or_else(|| named.first().copied())
}

/// The two models give the same answers: the notes about a model (`limits`, `origin`) and the figures beside it (`params`) are not
/// looked at, as a copy whose notes alone are old gains nothing (the screen shows the library's notes for it).
fn same_model(a: &Option<sch_core::SimModel>, b: &Option<sch_core::SimModel>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.text == b.text && a.name == b.name && a.kind == b.kind && a.element == b.element && a.pins == b.pins && a.units == b.units,
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// The fields of the copy that differ from the library's symbol, in words.
fn changes(old: &CustomSymbol, new: &CustomSymbol, old_fp: &str, new_fp: &str) -> Vec<&'static str> {
    let mut out = vec![];
    if !same_model(&old.sim, &new.sim) {
        out.push(if old.sim.is_none() { "モデル (新しく付いた)" } else { "モデル" });
    }
    if old.ratings != new.ratings {
        out.push("定格");
    }
    if old.shops != new.shops {
        out.push("店の型番");
    }
    if old.glyph != new.glyph {
        out.push("記号の形");
    }
    if old.programming != new.programming {
        out.push("書き込みの方法");
    }
    if old.companions != new.companions {
        out.push("推奨の周辺部品");
    }
    if old.prefix != new.prefix {
        out.push("部品番号の頭");
    }
    if old.pins != new.pins {
        out.push("ピン");
    }
    if !old_fp.is_empty() && old_fp != new_fp {
        out.push("フットプリント");
    }
    out
}

fn all_components(s: &Schematic) -> impl Iterator<Item = &Component> {
    s.components.iter().chain(s.sheets.iter().flat_map(|x| x.components.iter()))
}

/// The placed parts whose copy differs from the library now (each reference once, in order).
pub fn stale(s: &Schematic, lib: &[PartDef]) -> Vec<Stale> {
    let mut out: Vec<Stale> = vec![];
    for c in all_components(s) {
        if out.iter().any(|x| x.refdes == c.refdes) {
            continue;
        }
        let (Some(old), Some(p)) = (c.custom.as_ref(), source(c, lib)) else { continue };
        let new = p.symbol();
        let ch = changes(old, &new, &c.footprint, &p.footprint_name());
        if ch.is_empty() {
            continue;
        }
        let pins_differ = !same_pins_here(old, &new);
        // a new shape or new pins may be what cannot be taken: the part is only listed when something can be, or when a pin has
        // another number or name in the library now (the person must know)
        if (pins_differ || old.glyph != new.glyph) && !pin_renamed(old, &new) {
            let mut trial = s.clone();
            refresh_one(&mut trial, lib, &c.refdes);
            let after = all_components(&trial).find(|x| x.refdes == c.refdes).and_then(|x| Some(changes(x.custom.as_ref()?, &new, &x.footprint, &p.footprint_name())));
            if after.as_ref() == Some(&ch) {
                continue;
            }
        }
        out.push(Stale { refdes: c.refdes.clone(), part: p.name.clone(), pins_differ, changes: ch });
    }
    out
}

/// The library draws the pins of this placement's unit as the copy has them (a further unit in the library changes nothing here).
fn same_pins_here(old: &CustomSymbol, new: &CustomSymbol) -> bool {
    let here = |x: &CustomSymbol| -> Vec<(String, String, sch_core::PinSide)> { x.pins.iter().filter(|p| p.unit == old.unit).map(|p| (p.number.clone(), p.name.clone(), p.side)).collect() };
    here(old) == here(new)
}

/// A pin of the copy has another number or name in the library.
fn pin_renamed(old: &CustomSymbol, new: &CustomSymbol) -> bool {
    old.pins.iter().any(|p| !new.pins.iter().any(|q| q.number == p.number && q.name == p.name))
}

/// What `refresh_checked` did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refreshed {
    /// The references brought up to date.
    pub done: Vec<String>,
    /// Of those, the ones whose new symbol shape would have moved its pins off the wires: they keep the old shape.
    pub kept_shape: Vec<String>,
    /// The ones left as they were: even the old shape did not keep every pin on its net.
    pub skipped: Vec<String>,
}

/// For each pin of `refdes`, its net's name and the other pins on it (sorted): what the wiring of the part is.
fn wiring(s: &Schematic, refdes: &str) -> Vec<(String, String, Vec<(String, String)>)> {
    let nets = sch_core::extract(&s.flat());
    let mut out: Vec<(String, String, Vec<(String, String)>)> = nets
        .iter()
        .flat_map(|n| {
            n.pins.iter().filter(|p| p.refdes == refdes).map(move |p| {
                let mut others: Vec<(String, String)> = n.pins.iter().filter(|q| *q != p).map(|q| (q.refdes.clone(), q.pin.clone())).collect();
                others.sort();
                (p.pin.clone(), n.name.clone(), others)
            })
        })
        .collect();
    out.sort();
    out
}

/// Every placement of `refdes` (on any sheet: a part drawn in units has several), to change.
fn placements_mut<'a>(s: &'a mut Schematic, refdes: &'a str) -> impl Iterator<Item = &'a mut Component> {
    s.components.iter_mut().chain(s.sheets.iter_mut().flat_map(|x| x.components.iter_mut())).filter(move |c| c.refdes == refdes)
}

/// The library's symbol for a placement that has `old`: with the library's pins or the copy's, with its shape or the copy's.
fn fresh(old: &CustomSymbol, new: &CustomSymbol, take_pins: bool, take_shape: bool) -> CustomSymbol {
    let mut c = new.clone();
    c.unit = old.unit;
    if !take_shape {
        c.glyph = old.glyph.clone();
    }
    if !take_pins {
        c.pins = old.pins.clone();
        // the model goes with the pins: one made for the library's units would leave out a gate or a channel of a copy drawn as one
        // block, and one that asks for a pin the copy does not have has nothing to stand on
        let has = |n: &String| old.pins.iter().any(|p| p.number == *n);
        let fits = match (old.sim_pins(), c.sim_pins()) {
            (Some(was), Some(is)) => is.iter().all(has) && was.iter().all(|n| is.contains(n)),
            (None, Some(is)) => is.iter().all(has) && (c.sim.as_ref().is_none_or(|m| m.units.is_empty()) || old.units() > 1),
            (_, None) => true,
        };
        if !fits {
            c.sim = old.sim.clone();
        }
    }
    c
}

/// The parts `refdes` (all the stale ones when empty) brought up to the library: the library's symbol and footprint, the copy's
/// pins kept where the library's differ. Returns the references updated.
pub fn refresh(s: &mut Schematic, lib: &[PartDef], refdes: &[String]) -> Vec<String> {
    refresh_checked(s, lib, refdes).done
}

/// What was taken of the library for one part.
enum Taken {
    /// There was nothing to take.
    Nothing,
    All,
    /// The copy keeps its symbol shape.
    OldShape,
    /// Every way moved a pin off its wire: left as it was.
    Skipped,
}

/// Brings every placement of `refdes` up to the library, as much as leaves every wire on its pin: the library's pins and shape,
/// else one of them, else neither.
fn refresh_one(s: &mut Schematic, lib: &[PartDef], refdes: &str) -> Taken {
    let old: Vec<Component> = placements_mut(s, refdes).map(|c| c.clone()).collect();
    let news: Vec<Option<(CustomSymbol, String)>> = old.iter().map(|c| source(c, lib).map(|p| (p.symbol(), p.footprint_name()))).collect();
    let pairs = || old.iter().zip(&news).filter_map(|(c, n)| Some((c.custom.as_ref()?, c, n.as_ref()?)));
    if pairs().all(|(sym, c, (new, fp))| changes(sym, new, &c.footprint, fp).is_empty()) {
        return Taken::Nothing;
    }
    let pins_differ = pairs().any(|(sym, _, (new, _))| sym.pins != new.pins);
    let shape_differs = pairs().any(|(sym, _, (new, _))| sym.glyph != new.glyph);
    let before = wiring(s, refdes);
    for (take_pins, take_shape) in [(true, true), (true, false), (false, true), (false, false)] {
        if (!take_pins && !pins_differ) || (!take_shape && !shape_differs) {
            continue;
        }
        for ((c, was), new) in placements_mut(s, refdes).zip(&old).zip(&news) {
            let (Some(sym), Some((new, fp))) = (&was.custom, new) else { continue };
            c.custom = Some(fresh(sym, new, take_pins, take_shape));
            if !was.footprint.is_empty() {
                c.footprint = fp.clone();
            }
        }
        if wiring(s, refdes) == before {
            return if placements_mut(s, refdes).zip(&old).all(|(c, was)| *c == *was) {
                Taken::Nothing
            } else if take_shape {
                Taken::All
            } else {
                Taken::OldShape
            };
        }
    }
    for (c, was) in placements_mut(s, refdes).zip(old) {
        *c = was;
    }
    Taken::Skipped
}

/// `refresh`, keeping every wire on its pin: a new symbol shape (`glyph`) draws the pins elsewhere, which would leave the wires ending in
/// the air (the part silently out of the circuit). Each updated part's pins are compared with the nets they were on (`refresh_one`).
pub fn refresh_checked(s: &mut Schematic, lib: &[PartDef], refdes: &[String]) -> Refreshed {
    let mut out = Refreshed::default();
    let targets: Vec<String> = {
        let mut v: Vec<String> = vec![];
        for c in all_components(s) {
            if (refdes.is_empty() || refdes.contains(&c.refdes)) && !v.contains(&c.refdes) {
                v.push(c.refdes.clone());
            }
        }
        v
    };
    for r in targets {
        match refresh_one(s, lib, &r) {
            Taken::Nothing => {}
            Taken::All => out.done.push(r),
            Taken::OldShape => {
                out.kept_shape.push(r.clone());
                out.done.push(r);
            }
            Taken::Skipped => out.skipped.push(r),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib_part(name: &str) -> PartDef {
        crate::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap()).find(|p| p.name == name).unwrap()
    }

    /// A schematic whose relay was placed before the library part had a model: listed with its new model, brought up to date
    /// (the model in, the place and the reference kept); then nothing is listed. A part placed from the library as it is now is
    /// never listed.
    #[test]
    fn a_part_placed_before_its_model_gets_it() {
        let relay = lib_part("TQ2-L2-5V");
        let diode = lib_part("BAV199");
        let lib = vec![relay.clone(), diode.clone()];
        let mut s = Schematic::default();
        let k = s.add(sch_core::Kind::Custom, (10, 10), 1);
        let mut old = relay.symbol();
        old.sim = None;
        s.components[k].custom = Some(old);
        s.components[k].footprint = relay.footprint_name();
        let d = s.add(sch_core::Kind::Custom, (30, 10), 0);
        s.components[d].custom = Some(diode.symbol());
        s.components[d].footprint = diode.footprint_name();
        let (kref, pos) = (s.components[k].refdes.clone(), s.components[k].pos);
        let found = stale(&s, &lib);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].refdes, kref);
        assert_eq!(found[0].changes, ["モデル (新しく付いた)"]);
        assert!(!found[0].pins_differ);
        assert_eq!(refresh(&mut s, &lib, &[]), std::slice::from_ref(&kref));
        let c = &s.components[k];
        assert!(c.custom.as_ref().unwrap().sim.is_some() && c.pos == pos && c.refdes == kref && c.rot == 1);
        assert!(stale(&s, &lib).is_empty());
    }

    /// A copy whose pins differ from the library's keeps its pins (the wires end on them) and is said to differ there.
    #[test]
    fn the_pins_of_a_placed_part_are_kept() {
        let relay = lib_part("TQ2-L2-5V");
        let mut s = Schematic::default();
        let k = s.add(sch_core::Kind::Custom, (0, 0), 0);
        let mut old = relay.symbol();
        old.sim = None;
        old.pins.swap(0, 1);
        let pins = old.pins.clone();
        s.components[k].custom = Some(old);
        for (i, (_, at)) in s.components[k].pins().into_iter().enumerate() {
            s.labels.push(sch_core::Label { pos: at, text: format!("N{i}") });
        }
        let found = stale(&s, std::slice::from_ref(&relay));
        assert!(found[0].pins_differ && found[0].changes.contains(&"ピン"), "{found:?}");
        refresh(&mut s, std::slice::from_ref(&relay), &[]);
        let sym = s.components[k].custom.as_ref().unwrap();
        assert!(sym.sim.is_some() && sym.pins == pins, "the model in, the pins as they were");
    }

    /// A MOSFET placed before its library part said to draw it as a MOSFET (a box with three pins): the MOSFET's shape puts the pins
    /// elsewhere, which would leave the labels on its pins in the air. It is brought up to date (the rest of the copy is new) but keeps
    /// the box, and every pin stays on its net.
    #[test]
    fn a_new_shape_that_moves_the_pins_off_their_wires_is_not_taken() {
        let fet = crate::mosfet::bundled_parts().iter().find(|p| p.name == "PJD1NA60A").unwrap().clone();
        let mut s = Schematic::default();
        let k = s.add(sch_core::Kind::Custom, (10, 10), 0);
        let mut old = fet.symbol();
        old.glyph = String::new();
        old.ratings = Default::default();
        s.components[k].custom = Some(old);
        s.components[k].footprint = fet.footprint_name();
        for (i, (_, at)) in s.components[k].pins().into_iter().enumerate() {
            s.labels.push(sch_core::Label { pos: at, text: format!("N{i}") });
        }
        let r = s.components[k].refdes.clone();
        let before = wiring(&s, &r);
        assert_eq!(before.len(), 3);
        let done = refresh_checked(&mut s, std::slice::from_ref(&fet), &[]);
        assert_eq!(done.done, [r.clone()]);
        assert_eq!(done.kept_shape, [r.clone()]);
        let sym = s.components[k].custom.as_ref().unwrap();
        assert!(sym.glyph.is_empty() && sym.ratings == fet.symbol().ratings, "the old shape, the new ratings");
        assert_eq!(wiring(&s, &r), before);
    }

    /// A label of its own on every pin of every placement.
    fn wire_all(s: &mut Schematic) {
        let at: Vec<(i32, i32)> = s.components.iter().flat_map(|c| c.pins().into_iter().map(|p| p.1)).collect();
        for (i, pos) in at.into_iter().enumerate() {
            s.labels.push(sch_core::Label { pos, text: format!("N{i}") });
        }
    }

    /// A dual op amp placed when the library part had one channel only takes the part with both (its unit A is the same), and is then
    /// not listed any more.
    #[test]
    fn a_part_that_got_a_second_unit_takes_it() {
        let amp = lib_part("LM358");
        let lib = std::slice::from_ref(&amp);
        let mut s = Schematic::default();
        let k = s.add(sch_core::Kind::Custom, (10, 10), 0);
        let mut old = amp.symbol();
        old.pins.retain(|p| p.unit == 0);
        old.sim.as_mut().unwrap().units.clear();
        s.components[k].custom = Some(old);
        wire_all(&mut s);
        assert!(!stale(&s, lib)[0].pins_differ);
        refresh(&mut s, lib, &[]);
        assert_eq!(s.components[k].custom, Some(amp.symbol()));
        assert!(stale(&s, lib).is_empty());
    }

    /// Both placements of a part drawn in units are brought up to date, each keeping its unit.
    #[test]
    fn every_unit_of_a_part_is_updated_and_stays_that_unit() {
        let amp = lib_part("LM358");
        let mut s = Schematic::default();
        for unit in [1, 0] {
            let k = s.add(sch_core::Kind::Custom, (10, 10 + 30 * unit as i32), 0);
            let mut old = amp.symbol();
            old.unit = unit;
            old.sim = None;
            s.components[k].custom = Some(old);
            s.components[k].refdes = "U1".into();
        }
        wire_all(&mut s);
        assert_eq!(refresh(&mut s, std::slice::from_ref(&amp), &[]), ["U1"]);
        let units: Vec<(u8, bool)> = s.components.iter().map(|c| c.custom.as_ref().map(|x| (x.unit, x.sim.is_some())).unwrap()).collect();
        assert_eq!(units, [(1, true), (0, true)]);
    }

    /// A dual op amp drawn as one block with a model of both channels: the library's model is of one channel per unit, which would
    /// leave the second one out. The block keeps its pins and its model, takes the rest, and is not listed again for ever.
    #[test]
    fn a_block_keeps_the_model_of_all_its_channels() {
        let amp = lib_part("LM358");
        let lib = std::slice::from_ref(&amp);
        let mut s = Schematic::default();
        let k = s.add(sch_core::Kind::Custom, (10, 10), 0);
        let mut old = amp.symbol();
        for p in &mut old.pins {
            p.unit = 0;
        }
        let sim = old.sim.as_mut().unwrap();
        sim.units.clear();
        sim.pins = old.pins.iter().map(|p| p.number.clone()).collect();
        old.ratings = Default::default();
        s.components[k].custom = Some(old.clone());
        wire_all(&mut s);
        assert_eq!(refresh(&mut s, lib, &[]).len(), 1);
        let got = s.components[k].custom.clone().unwrap();
        assert!(got.pins == old.pins && got.sim == old.sim && got.ratings == amp.symbol().ratings);
        assert!(stale(&s, lib).is_empty(), "{:?}", stale(&s, lib));
    }
}
