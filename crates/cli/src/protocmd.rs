//! `mount REF auto|direct|leaded|wired|lands`: how a part goes onto a board built by hand (`Component::mount`, L12), `mount REF
//! adapter=DIP6 width=2 pads=1,3,5`: on an adapter board with the pad of each pin (`Component::adapter`), and
//! `proto perf|strip`: the schematic laid out on a perfboard or a stripboard as the app's prototype tab does (`sch_core::perfboard`,
//! `sch_core::stripboard`): each part's holes and way on, the wires on top, the bare wires or cuts, the supplies off the board, what to
//! get for the sockets and adapters, the check against the schematic and the requirements table's rules, and the drawing to print.

use crate::session::{obj, opt, options, Session};
use crate::Res;
use sch_core::mount::{AdapterSpec, MountChoice};
use sch_core::stripboard::{hole_name, strip_check, strip_layout_in, strip_rules, strip_unjoined, Stock, StripOptions};
use serde_json::{json, Value};

const MOUNT_USAGE: &str = "mount REF auto|direct|leaded|wired|lands | mount REF adapter=DIP<n>|SIP<n> [width=HOLES] [pads=P1,P2,...]   (how the part goes onto a stripboard, perfboard or breadboard: auto = from its footprint (a DIP chip in a socket, a SOP on an adapter, a chip resistor as the leaded part); direct = soldered straight in; leaded = the leaded part of the same value instead of the chip; wired = the chip with a lead soldered to each end, put through two holes (stays the chip on the parts list); lands = the chip on the copper side across two holes side by side; adapter= an adapter board of n pins in two rows width holes apart (DIP, 3 when not given) or one row (SIP), pads= the adapter's pad of each pin in the pin order (pin 1's first; pads counted as a DIP's, down one row and back up the other; not given: pin n on pad n), the pads with no pin stay empty)";

const PROTO_USAGE: &str = "proto perf|strip [board=akizuki-a|b|c|c-jp|d|d4|45] [cols=N] [rows=N] [holes=1] [back=1] [svg=FILE.svg] [face=parts|copper]   (the schematic laid out on a perfboard or a stripboard as the app's prototype tab does: board= a perfboard sold as it is, with its real holes; cols / rows the board's size in holes (or the size saved by the app), holes=1 mounting holes in the corners kept free, back=1 the 0805 / 1206 chips on the copper side; svg= writes the drawing to print, from the parts' side or the copper side)";

impl Session {
    pub fn mount(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let r = pos.first().ok_or(MOUNT_USAGE)?;
        let c = self.sch.components.iter_mut().find(|c| !c.kind.is_power_symbol() && c.refdes.eq_ignore_ascii_case(r)).ok_or_else(|| format!("no part {r}"))?;
        let leads = c.pins().len();
        let fits: Vec<&str> = MountChoice::ALL.into_iter().filter(|m| m.fits(c, leads)).map(|m| m.key()).collect();
        if let Some(kind) = opt(&kv, "adapter") {
            if pos.len() != 1 {
                return Err(MOUNT_USAGE.into());
            }
            let a = adapter_spec(kind, opt(&kv, "width"), opt(&kv, "pads"))?;
            if let Some(why) = a.problem(leads) {
                return Err(format!("{}: {why}", c.refdes));
            }
            c.adapter = Some(a);
            c.mount = None;
        } else if let [_, how] = pos.as_slice()
            && kv.is_empty()
            && how.eq_ignore_ascii_case("auto")
        {
            c.mount = None;
            c.adapter = None;
        } else {
            let [_, how] = pos.as_slice() else { return Err(MOUNT_USAGE.into()) };
            if !kv.is_empty() {
                return Err(MOUNT_USAGE.into());
            }
            let m = MountChoice::from_key(how).ok_or(MOUNT_USAGE)?;
            if !m.fits(c, leads) {
                return Err(format!("{} cannot go on as '{how}' (for this part: auto, {}; leaded, wired and lands are for a two-lead chip, lands for a chip resistor or capacitor)", c.refdes, fits.join(", ")));
            }
            c.mount = Some(m);
            c.adapter = None;
        }
        let c = &*c;
        let way = sch_core::mount::mount_for(c, leads);
        let mut answer = json!({"ref": c.refdes, "mount": mount_word(c), "how": way.describe(), "choices": fits});
        if let Some(a) = &c.adapter {
            answer["adapter"] = json!({"pins": a.pins, "width": a.width, "pads": a.pads});
        }
        Ok(obj(answer))
    }

    /// The board saved by the app with the schematic (`strip_size` mm, `strip_stock`, `strip_mount_holes`), as the defaults. A board
    /// sold as it is counts on a perfboard only.
    fn saved_board(&self, perf: bool) -> StripOptions {
        let size = self.extras.get("strip_size").and_then(|v| Some((v.get(0)?.as_f64()? as f32, v.get(1)?.as_f64()? as f32)));
        let stock = self.extras.get("strip_stock").and_then(Value::as_str).and_then(Stock::from_key).filter(|_| perf);
        StripOptions::for_board(size, stock, self.extras.get("strip_mount_holes").and_then(Value::as_bool).unwrap_or(false))
    }

    pub fn proto(&mut self, args: &[String]) -> Res {
        let (pos, kv) = options(args);
        let kind = pos.first().map(|s| s.to_ascii_lowercase()).ok_or(PROTO_USAGE)?;
        let perf = match kind.as_str() {
            "perf" | "perfboard" => true,
            "strip" | "stripboard" => false,
            _ => return Err(PROTO_USAGE.into()),
        };
        let num = |k: &str| -> Result<Option<u16>, String> { opt(&kv, k).map(|v| v.parse::<u16>().ok().filter(|n| *n > 0).ok_or_else(|| format!("{k}={v}: a number of holes"))).transpose() };
        let mut saved = self.saved_board(perf);
        if let Some(key) = opt(&kv, "board") {
            let keys = || Stock::ALL.map(Stock::key).join(", ");
            let stock = Stock::from_key(key).filter(|_| perf).ok_or_else(|| format!("board={key}: a perfboard sold as it is ({})", keys()))?;
            saved = StripOptions::for_board(None, Some(stock), saved.mount_holes);
        }
        let (cols, rows) = (num("cols")?, num("rows")?);
        let opt_ = StripOptions {
            cols: cols.or(saved.cols),
            rows: rows.or(saved.rows),
            chips_back: opt(&kv, "back") == Some("1"),
            mount_holes: opt(&kv, "holes").map_or(saved.mount_holes, |v| v == "1"),
            // (a size in holes is another board)
            stock: saved.stock.filter(|_| cols.is_none() && rows.is_none()),
        };
        // (the parts' bodies kept apart, as the app does)
        let rooms = part_lib::hand_board::hand_rooms(&self.sch, self.lib.clone());
        let l = if perf { sch_core::perfboard::perf_layout_in(&self.sch, opt_, &rooms) } else { strip_layout_in(&self.sch, opt_, &rooms) };
        let clashes: Vec<Value> = part_lib::hand_board::hand_clashes(&l, &self.sch, &self.lib)
            .into_iter()
            .map(|c| json!({"parts": [c.a, c.b], "apart_by_mm": (c.move_by * 10.0).round() / 10.0}))
            .collect();
        let mounts: Vec<(String, sch_core::mount::Mount)> = l.parts.iter().map(|p| (p.refdes.clone(), p.mount.clone())).collect();
        let choice = |r: &str| self.sch.components.iter().find(|c| c.refdes == r).map_or("auto", mount_word);
        let parts: Vec<Value> = l
            .parts
            .iter()
            .map(|p| json!({"part": p.refdes, "mount": choice(&p.refdes), "how": p.mount.describe(), "leads": p.leads.iter().map(|(pin, a)| json!({"pin": pin, "hole": hole_name(*a)})).collect::<Vec<_>>()}))
            .collect();
        let links: Vec<Value> = l.links.iter().map(|k| json!({"from": hole_name(k.a), "to": hole_name(k.b), "net": k.net, "side": if k.back { "copper" } else { "parts" }, "tinned": k.tinned})).collect();
        let wires = |v: &[(sch_core::stripboard::At, sch_core::stripboard::At)]| -> Vec<Value> { v.iter().map(|(a, b)| json!({"from": hole_name(*a), "to": hole_name(*b)})).collect() };
        let bare = if perf { wires(&l.perf_spans()).into_iter().chain(wires(&l.bare)).collect::<Vec<_>>() } else { wires(&l.bare) };
        let off: Vec<Value> = l.off.iter().map(|(r, v)| json!({"part": r, "pins": v.iter().map(|(pin, net, a)| json!({"pin": pin, "net": net, "hole": hole_name(*a)})).collect::<Vec<_>>()})).collect();
        let get: Vec<Value> = sch_core::mount::shopping(&mounts).into_iter().map(|(item, n, ps)| json!({"item": item, "count": n, "parts": ps})).collect();
        let problems = strip_check(&self.sch, &l);
        let unjoined: Vec<String> = strip_unjoined(&self.sch, &l).into_iter().map(|(net, a, b)| format!("{net}: {} - {}", hole_name(a), hole_name(b))).collect();
        let rules: Vec<Value> = strip_rules(&self.sch, &l).into_iter().map(|r| json!({"ok": r.ok, "message": r.message})).collect();
        let mut answer = json!({
            "board": if perf { "perfboard" } else { "stripboard" }, "cols": l.cols, "rows": l.rows,
            "parts": parts, "links": links, "bare": bare, "off_board": off, "get": get,
            "problems": problems, "unjoined": unjoined, "rules": rules, "clashes": clashes, "keepout_used": l.in_keepout().len(),
        });
        if let (Some(cols), Some(rows)) = (opt_.cols, opt_.rows) {
            let need = l.extent();
            answer["fits"] = json!({"cols": cols, "rows": rows, "ok": need.0 <= cols && need.1 <= rows, "stock": opt_.stock.map(Stock::key)});
        }
        if !perf {
            answer["cuts"] = json!(l.cuts.iter().map(|a| hole_name(*a)).collect::<Vec<_>>());
        }
        if let Some(f) = opt(&kv, "svg") {
            let face = match opt(&kv, "face").unwrap_or("parts") {
                "parts" | "top" => sch_core::strip_print::Face::Parts,
                "copper" | "bottom" => sch_core::strip_print::Face::Copper,
                other => return Err(format!("face={other}: parts or copper")),
            };
            std::fs::write(f, sch_core::strip_print::strip_print_svg(&self.sch, &l.clone().on_stock(opt_.stock), face, perf, "ccad")).map_err(|e| format!("{f}: {e}"))?;
            answer["svg"] = json!(f);
        }
        Ok(obj(answer))
    }
}

/// The way on as the script says it: "adapter" for an adapter board chosen with its pads, else the choice's word or "auto".
fn mount_word(c: &sch_core::Component) -> &'static str {
    if c.adapter.is_some() {
        "adapter"
    } else {
        c.mount.map(|m| m.key()).unwrap_or("auto")
    }
}

/// `adapter=DIP6 width=2 pads=1,3,5` as an adapter board: DIP<n> two rows `width` holes apart (3 when not given), SIP<n> one row.
fn adapter_spec(kind: &str, width: Option<&str>, pads: Option<&str>) -> Result<AdapterSpec, String> {
    let up = kind.to_ascii_uppercase();
    let (two_rows, n) = if let Some(n) = up.strip_prefix("DIP") {
        (true, n)
    } else if let Some(n) = up.strip_prefix("SIP") {
        (false, n)
    } else {
        return Err(format!("adapter={kind}: DIP<n> (two rows) or SIP<n> (one row), e.g. adapter=DIP6"));
    };
    let pins: u16 = n.trim_start_matches('-').parse().map_err(|_| format!("adapter={kind}: the number of pins after DIP or SIP, e.g. DIP6"))?;
    let width = match (two_rows, width) {
        (false, Some(_)) => return Err("width= is for a two-row adapter (DIP<n>)".into()),
        (false, None) => 0,
        (true, None) => 3,
        (true, Some(w)) => w.parse::<u16>().ok().filter(|w| *w > 0).ok_or_else(|| format!("width={w}: the holes between the two rows (2 = 0.2 inch)"))?,
    };
    let pads = match pads {
        None => vec![],
        Some(v) => v.split(',').map(|p| p.trim().parse::<u16>().map_err(|_| format!("pads={v}: the pad numbers separated by commas, e.g. pads=1,3,5"))).collect::<Result<_, _>>()?,
    };
    Ok(AdapterSpec { pins, width, pads })
}
