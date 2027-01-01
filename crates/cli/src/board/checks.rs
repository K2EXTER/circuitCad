//! Board commands that check or measure: impedance, class, drc, quality, status, currents, postlayout, check.

use super::*;

impl Session {
    pub(super) fn board_nets(&mut self, rest: &[String]) -> Res {
        // board nets [sort=name|class|pads|length|detour|vias|width|current|open|delay] [asc=1|desc=1] [csv=file]: one row per net (the editor's
        // "ネットの一覧"): class, pads, track length in all and per layer, detour, vias, thinnest / widest track, current and the width it needs, pours, open connections
        let (_, kv) = options(rest);
        let board = self.board_mut()?;
        let mut rows = pcb_core::nettable::net_table(board, None);
        let by = match opt(&kv, "sort") {
            None => pcb_core::nettable::SortBy::Name,
            Some(s) => pcb_core::nettable::SortBy::parse(s).ok_or_else(|| format!("sort={s}: use name, class, pads, length, detour, vias, width, current, open or delay"))?,
        };
        let numeric = !matches!(by, pcb_core::nettable::SortBy::Name | pcb_core::nettable::SortBy::Class);
        let desc = if numeric { opt(&kv, "asc") != Some("1") } else { opt(&kv, "desc") == Some("1") };
        pcb_core::nettable::sort_rows(&mut rows, by, desc);
        if let Some(file) = opt(&kv, "csv") {
            std::fs::write(file, pcb_core::nettable::table_csv(&rows)).map_err(|e| format!("{file}: {e}"))?;
        }
        let r2 = |v: f64| (v * 100.0).round() / 100.0;
        let list: Vec<Value> = rows
            .iter()
            .map(|r| {
                json!({"net": r.net, "class": r.class, "pads": r.pads, "length_mm": r2(r.length),
                    "by_layer_mm": r.by_layer.iter().map(|(k, v)| (k.clone(), json!(r2(*v)))).collect::<serde_json::Map<String, Value>>(),
                    "detour": r.detour().map(r2), "vias": r.vias, "thinnest_mm": r2(r.thinnest), "widest_mm": r2(r.widest),
                    "current_a": (r.current > 0.0).then_some(r.current), "recommended_mm": (r.current > 0.0).then(|| r2(r.needed)), "pours": r.pours, "open": r.open,
                    // the transmission-line check (tline): the delay of the longest way, the rise time it is held against and the length past which it acts as a line
                    "delay_ps": r.line.as_ref().map(|l| l.delay_ps.round()), "rise_ns": r.line.as_ref().map(|l| l.rise_ns),
                    "rise_from": r.line.as_ref().map(|l| if l.from == pcb_core::tline::RiseFrom::Class { "class" } else { "default" }),
                    "line_mm": r.line.as_ref().map(|l| r2(l.critical_mm)), "acts_as_line": r.line.as_ref().map(|l| l.is_line())})
            })
            .collect();
        Ok(obj(json!({"nets": list, "count": rows.len(), "open": rows.iter().map(|r| r.open).sum::<usize>()})))
    }

    pub(super) fn board_stackup(&mut self, rest: &[String]) -> Res {
        // the layer table (`pcb_core::layerstack`): each copper layer's thickness and plane, each insulating layer's thickness, εr, kind
        //   board stackup                                  -> the table and what a track on each layer runs over (its 50 ohm width)
        //   board stackup typical | off                    -> the usual 1.6 mm stack of this many layers / no table (the simple stack-up)
        //   board stackup copper=LAYER [um=17.5] [plane=on|off]
        //   board stackup gap=N [mm=0.2] [er=4.4] [kind=core|prepreg]   (N from 1: between the N-th and the next copper layer)
        let usage = "board stackup [typical|off] | copper=LAYER [um=] [plane=on|off] | gap=N [mm=] [er=] [kind=core|prepreg]";
        let (words, kv) = options(rest);
        let board = self.board_mut()?;
        let total = board.inner_layers as usize + 2;
        match words.first().map(|w| w.as_str()) {
            Some("typical") => board.layer_stack = Some(pcb_core::layerstack::LayerStack::typical(total)),
            Some("off") => board.layer_stack = None,
            Some(_) => return Err(usage.into()),
            None => {}
        }
        let positive = |k: &str, v: &str| v.parse::<f64>().ok().filter(|x| x.is_finite() && *x > 0.0).ok_or_else(|| format!("{k}={v}: a number above 0 is expected"));
        if let Some(l) = opt(&kv, "copper") {
            let side = pcb_core::model::Side::from_key(l).filter(|s| board.copper_layers().contains(s)).ok_or_else(|| format!("copper={l}: a copper layer of this board (top, inner1 ..., bottom)"))?;
            let i = pcb_core::layerstack::layer_index(side, board.inner_layers);
            let t = board.layer_stack.get_or_insert_with(|| pcb_core::layerstack::LayerStack::typical(total));
            if let Some(v) = opt(&kv, "um") {
                t.copper[i].um = positive("um", v)?;
            }
            match opt(&kv, "plane") {
                Some("on" | "1" | "yes") => t.copper[i].plane = true,
                Some("off" | "0" | "no") => t.copper[i].plane = false,
                Some(o) => return Err(format!("plane={o}: use on or off")),
                None => {}
            }
        } else if let Some(g) = opt(&kv, "gap") {
            let n = g.parse::<usize>().ok().filter(|n| (1..total).contains(n)).ok_or_else(|| format!("gap={g}: 1 to {} (the insulating layers from the top)", total - 1))?;
            let t = board.layer_stack.get_or_insert_with(|| pcb_core::layerstack::LayerStack::typical(total));
            let d = &mut t.dielectric[n - 1];
            if let Some(v) = opt(&kv, "mm") {
                d.mm = positive("mm", v)?;
            }
            if let Some(v) = opt(&kv, "er") {
                d.er = v.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 1.0).ok_or_else(|| format!("er={v}: a permittivity of 1 or more"))?;
            }
            match opt(&kv, "kind") {
                Some("core") => d.prepreg = false,
                Some("prepreg") => d.prepreg = true,
                Some(o) => return Err(format!("kind={o}: use core or prepreg")),
                None => {}
            }
        }
        let Some(t) = board.layer_table().cloned() else {
            let s = board.stackup;
            let stale = board.layer_stack.as_ref().map(|t| t.copper.len());
            return Ok(obj(json!({"table": false, "stale_table_layers": stale, "stackup": {"er": s.er, "height": s.height, "gap": s.plane_gap, "copper_um": s.copper_um}})));
        };
        let layers: Vec<Value> = board
            .copper_layers()
            .iter()
            .enumerate()
            .map(|(i, side)| {
                let c = t.copper[i];
                let mut o = json!({"layer": side.key(), "um": c.um, "plane": c.plane});
                if let Some((kind, s)) = t.stackup_for(&board.stackup, i) {
                    let w = pcb_core::fieldsolve::width_for(&s, &pcb_core::fieldsolve::Section::single(kind, 0.0), 50.0);
                    o["track"] = match kind {
                        pcb_core::impedance::Kind::Microstrip => json!({"kind": "microstrip", "height_mm": s.height, "er": s.er, "width_50_ohm": w}),
                        pcb_core::impedance::Kind::Stripline => {
                            json!({"kind": "stripline", "planes_apart_mm": s.plane_gap, "above_lower_plane_mm": s.strip_bottom(), "er_below": s.er, "er_above": s.er_up(), "width_50_ohm": w})
                        }
                    };
                }
                o
            })
            .collect();
        let gaps: Vec<Value> = t.dielectric.iter().enumerate().map(|(n, d)| json!({"gap": n + 1, "mm": d.mm, "er": d.er, "kind": if d.prepreg { "prepreg" } else { "core" }})).collect();
        Ok(obj(json!({"table": true, "total_mm": t.total_mm(), "layers": layers, "gaps": gaps})))
    }

    pub(super) fn board_impedance(&mut self, rest: &[String]) -> Res {
        // the impedance of a track and the width for a wanted one, from the field solver (the finished copper, the mask):
        //   board impedance [er=4.5] [height=1.53] [gap=0.36] [copper=35] [etch=25] [mask=20] [mask_top=10] [mask_er=3.8]
        //                   [layer=outer|inner] [ground_gap=G] [method=field|formula]
        //                   width=W [space=S]        -> the impedance of a track of width W (a pair S apart: also differential)
        //                   target=Z                 -> the width for Z ohm
        //                   diff=Z space=S          -> the width of each track of a pair S apart for Z ohm differential
        //                   diff=Z width=W          -> the space of a pair of tracks of width W for Z ohm differential
        // `er` ... `mask_er` set the layer stack of the board first (and keep it). `ground_gap` puts ground copper beside the track(s)
        // that far from their outer edge (a grounded coplanar line). `method=formula` gives the textbook closed forms (+-10 %) instead.
        use pcb_core::fieldsolve as fs;
        let (_, kv) = options(rest);
        let board = self.board_mut()?;
        let num = |k: &str, zero_ok: bool| -> Result<Option<f64>, String> {
            opt(&kv, k)
                .map(|v| v.parse::<f64>().ok().filter(|x| (*x > 0.0 || (zero_ok && *x == 0.0)) && x.is_finite()).ok_or_else(|| format!("{k}={v}: a {} number is expected", if zero_ok { "non-negative" } else { "positive" })))
                .transpose()
        };
        let get = |k: &str| num(k, false);
        for (k, zero_ok, field) in [
            ("er", false, &mut board.stackup.er as &mut f64),
            ("height", false, &mut board.stackup.height),
            ("gap", false, &mut board.stackup.plane_gap),
            ("copper", false, &mut board.stackup.copper_um),
            ("etch", true, &mut board.stackup.etch_um),
            ("mask", true, &mut board.stackup.mask_um),
            ("mask_top", true, &mut board.stackup.mask_top_um),
            ("mask_er", false, &mut board.stackup.mask_er),
        ] {
            if let Some(v) = num(k, zero_ok)? {
                *field = v;
            }
        }
        // the layer: outer / inner, or one by name (top, inner1 ... bottom); with a layer table its planes and materials come from it
        let side = match opt(&kv, "layer") {
            Some("outer") | None => pcb_core::model::Side::Top,
            Some("inner") => pcb_core::model::Side::Inner(1),
            Some(o) => pcb_core::model::Side::from_key(o).filter(|s| board.copper_layers().contains(s) || board.layer_table().is_none()).ok_or_else(|| format!("layer={o}: use outer, inner or a copper layer of this board (top, inner1 ..., bottom)"))?,
        };
        let (kind, s) = if board.layer_table().is_some() && board.copper_layers().contains(&side) {
            board.stackup_on(side)
        } else {
            (pcb_core::impedance::Kind::of(side), board.stackup)
        };
        let field = match opt(&kv, "method") {
            Some("field") | None => true,
            Some("formula") => false,
            Some(o) => return Err(format!("method={o}: use field (the field solver) or formula (the textbook closed forms, +-10 %)")),
        };
        let ground_gap = get("ground_gap")?;
        if ground_gap.is_some() && !field {
            return Err("ground_gap= needs method=field: the closed forms have no ground beside the track".into());
        }
        let sec = fs::Section { kind, width: 0.0, space: None, ground_gap };
        let round = |x: f64| (x * 1000.0).round() / 1000.0;
        let (width, space, target, diff) = (get("width")?, get("space")?, get("target")?, get("diff")?);
        let mut out = json!({"layer": kind.label(), "method": if field { "field" } else { "formula" },
            "stackup": {"er": s.er, "height": s.height, "gap": s.plane_gap, "copper_um": s.copper_um, "etch_um": s.etch_um, "mask_um": s.mask_um, "mask_top_um": s.mask_top_um, "mask_er": s.mask_er, "track_above_plane_mm": (kind == pcb_core::impedance::Kind::Stripline).then(|| s.strip_bottom()), "er_above": s.er_up()}, "from_layer_table": board.layer_table().is_some()});
        let m = out.as_object_mut().unwrap();
        if let Some(g) = ground_gap {
            m.insert("ground_gap".into(), json!(g));
        }
        // the answer for the width (and space) found: the impedance and, from the solver, εeff and the delay
        let (w, sp) = match (target, diff) {
            (Some(z), None) => {
                let w = if field { fs::width_for(&s, &sec, z) } else { pcb_core::impedance::width_for(&s, kind, z) };
                let w = w.ok_or_else(|| format!("target={z}: no track width gives that impedance on this layer stack"))?;
                m.insert("target".into(), json!(z));
                (Some(round(w)), None)
            }
            (None, Some(z)) => match (width, space) {
                (None, Some(sp)) => {
                    let w = if field { fs::width_for_differential(&s, &sec, sp, z) } else { pcb_core::impedance::width_for_differential(&s, kind, sp, z) };
                    let w = w.ok_or_else(|| format!("diff={z} space={sp}: no track width gives that differential impedance"))?;
                    m.insert("diff".into(), json!(z));
                    (Some(round(w)), Some(sp))
                }
                (Some(w), None) => {
                    let sp = if field { fs::space_for_differential(&s, &sec, w, z) } else { pcb_core::impedance::space_for_differential(&s, kind, w, z) };
                    let sp = sp.ok_or_else(|| format!("diff={z} width={w}: no space gives that differential impedance"))?;
                    m.insert("diff".into(), json!(z));
                    (Some(w), Some(round(sp)))
                }
                _ => return Err("diff=Z needs width=W (to find the space) or space=S (to find the width), one of them".into()),
            },
            (Some(_), Some(_)) => return Err("target=Z and diff=Z are two questions: ask one at a time".into()),
            (None, None) => (width, space),
        };
        if let Some(w) = w {
            m.insert("width".into(), json!(w));
            if let Some(sp) = sp {
                m.insert("space".into(), json!(sp));
            }
            if field {
                let mode = |md: &fs::Mode| json!({"z": round(md.z), "er_eff": round(md.er_eff), "delay_ps_mm": round(md.delay_ps_mm), "c_pf_m": round(md.c_pf_m), "l_nh_m": round(md.l_nh_m)});
                let one = fs::solve(&s, &fs::Section { width: w, space: None, ..sec });
                m.insert("z0".into(), json!(round(one.main_z())));
                if let fs::Solved::Single(md) = one {
                    m.insert("er_eff".into(), json!(round(md.er_eff)));
                    m.insert("delay_ps_mm".into(), json!(round(md.delay_ps_mm)));
                    m.insert("single".into(), mode(&md));
                }
                if let Some(sp) = sp {
                    let pair = fs::solve(&s, &fs::Section { width: w, space: Some(sp), ..sec });
                    m.insert("zdiff".into(), json!(round(pair.main_z())));
                    m.insert("zcommon".into(), json!(pair.common_z().map(round)));
                    if let fs::Solved::Pair { odd, even } = pair {
                        m.insert("odd".into(), mode(&odd));
                        m.insert("even".into(), mode(&even));
                    }
                }
                // the closed forms next to it, to see how far off a rule of thumb is
                let mut f = json!({"z0": round(pcb_core::impedance::single_ended(&s, kind, w))});
                if let Some(sp) = sp {
                    f["zdiff"] = json!(round(pcb_core::impedance::differential(&s, kind, w, sp)));
                }
                if ground_gap.is_none() {
                    m.insert("formula".into(), f);
                }
            } else {
                m.insert("z0".into(), json!(round(pcb_core::impedance::single_ended(&s, kind, w))));
                if let Some(sp) = sp {
                    m.insert("zdiff".into(), json!(round(pcb_core::impedance::differential(&s, kind, w, sp))));
                }
            }
        }
        Ok(obj(out))
    }

    pub(super) fn board_class(&mut self, rest: &[String]) -> Res {
        // net classes: `board class` lists them; `board class NAME [width=mm] [clearance=mm] [via=dia/drill] [nets=A,B] [role=power|switching|
        // sense|analog|logic|none]` makes or changes one (a net listed in it leaves its other class); `board class NAME remove=1` deletes it.
        // `gap=OTHER:mm` is the clearance between two classes.
        // The role is the order the router takes the nets in (a big current first, then switching, sensing, analog, logic), and a sensing
        // line gets no vias.
        let (pos, kv) = options(rest);
        let board = self.board_mut()?;
        let Some(name) = pos.first() else {
            let list: Vec<Value> = board.net_classes.iter().map(|c| class_json(c)).collect();
            let gaps: Vec<Value> = board.class_gaps.iter().map(|g| json!({"between": [g.a, g.b], "clearance": g.clearance})).collect();
            return Ok(obj(json!({"classes": list, "gaps": gaps})));
        };
        if opt(&kv, "remove") == Some("1") {
            let before = board.net_classes.len();
            board.net_classes.retain(|c| &c.name != name);
            board.class_gaps.retain(|g| &g.a != name && &g.b != name);
            return Ok(obj(json!({"removed": before - board.net_classes.len()})));
        }
        let k = match board.net_classes.iter().position(|c| &c.name == name) {
            Some(k) => k,
            None => {
                board.net_classes.push(pcb_core::NetClass { name: name.clone(), ..Default::default() });
                board.net_classes.len() - 1
            }
        };
        let floor = board.rules.clone();
        if let Some(w) = opt(&kv, "width") {
            let w = num(w)?;
            if w + 1e-9 < floor.min_track_width {
                return Err(format!("width={w}: thinner than the board's minimum track width {} mm", floor.min_track_width));
            }
            board.net_classes[k].track_width = w;
        }
        if let Some(c) = opt(&kv, "clearance") {
            let c = num(c)?;
            if c + 1e-9 < floor.min_clearance {
                return Err(format!("clearance={c}: less than the board's minimum clearance {} mm", floor.min_clearance));
            }
            board.net_classes[k].clearance = c;
        }
        // `gap=OTHER:3` the clearance between this class and OTHER (this class's own name: between its nets), in the place of the two
        // classes' own; `gap=OTHER:none` takes it away
        for (_, v) in kv.iter().filter(|(key, _)| key.as_str() == "gap") {
            let (other, mm) = v.rsplit_once(':').ok_or("gap=CLASS:MM, e.g. gap=Logic:3 (or gap=Logic:none)")?;
            if !board.net_classes.iter().any(|c| c.name == other) {
                return Err(format!("gap={v}: there is no net class named {other}"));
            }
            let mm = match mm {
                "none" => None,
                _ => Some(num(mm)?),
            };
            if let Some(mm) = mm.filter(|mm| *mm + 1e-9 < floor.min_clearance) {
                return Err(format!("gap={v}: {mm} mm is less than the board's minimum clearance {} mm", floor.min_clearance));
            }
            board.set_class_gap(name, other, mm);
        }
        if let Some(v) = opt(&kv, "via") {
            let (d, h) = v.split_once('/').ok_or("via=DIAMETER/DRILL, e.g. via=0.8/0.4")?;
            let (d, h) = (num(d)?, num(h)?);
            if h >= d {
                return Err(format!("via={v}: the drill must be smaller than the diameter"));
            }
            (board.net_classes[k].via_diameter, board.net_classes[k].via_drill) = (d, h);
        }
        if let Some(r) = opt(&kv, "role") {
            board.net_classes[k].role = pcb_core::model::Role::parse(r).ok_or_else(|| format!("role={r}: use power, switching, sense, analog, logic or none"))?;
        }
        if let Some(v) = opt(&kv, "order") {
            board.net_classes[k].order = match v {
                "role" | "auto" => None,
                _ => Some(v.parse::<u8>().ok().filter(|n| *n <= 9).ok_or_else(|| format!("order={v}: a number from 0 to 9, or `role`"))?),
            };
        }
        if let Some(v) = opt(&kv, "layers") {
            let mut list = vec![];
            if v != "any" && !v.is_empty() {
                for key in v.split(',') {
                    let s = pcb_core::model::Side::from_key(key).filter(|s| board.copper_layers().contains(s)).ok_or_else(|| format!("layers={key}: a copper layer of this board (top, bottom, inner1 ...), or `any`"))?;
                    list.push(s);
                }
            }
            board.net_classes[k].layers = list;
        }
        if let Some(v) = opt(&kv, "max_length") {
            board.net_classes[k].max_length = v.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| format!("max_length={v}: a number of 0 or more (mm)"))?;
        }
        if let Some(v) = opt(&kv, "rise") {
            // the rise time (ns) of the edges on these nets, for the transmission-line check; 0 or `default` goes back to the rule of thumb
            board.net_classes[k].rise_ns = match v {
                "default" | "0" => None,
                _ => Some(v.parse::<f64>().ok().filter(|x| x.is_finite() && *x > 0.0).ok_or_else(|| format!("rise={v}: a rise time in ns above 0, or `default`"))?),
            };
        }
        if let Some(v) = opt(&kv, "max_vias") {
            board.net_classes[k].max_vias = v.parse::<u32>().map_err(|_| format!("max_vias={v}: a whole number of 0 or more (0 = no limit)"))?;
        }
        if let Some(v) = opt(&kv, "max_neck") {
            board.net_classes[k].max_neck = v.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| format!("max_neck={v}: a number of 0 or more (mm)"))?;
        }
        if let Some(v) = opt(&kv, "vias") {
            board.net_classes[k].no_vias = match v {
                "none" => Some(true),
                "allow" => Some(false),
                "role" => None,
                _ => return Err(format!("vias={v}: use none, allow or role")),
            };
        }
        if let Some(n) = opt(&kv, "nets") {
            let nets: Vec<String> = n.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            for (j, other) in board.net_classes.iter_mut().enumerate() {
                if j != k {
                    other.nets.retain(|x| !nets.contains(x));
                }
            }
            board.net_classes[k].nets = nets;
        }
        // width exceptions: `except=NET from=X,Y to=X,Y [except_width=mm]` keeps the tracks along that stretch out of the width checks and the
        // slider (without except_width, with the width of a track that lies along it); `except_clear=NET` takes all of that net's away
        if let Some(net) = opt(&kv, "except_clear") {
            board.net_classes[k].width_exceptions.retain(|e| e.net != net);
        }
        if let Some(net) = opt(&kv, "except") {
            if !board.net_classes[k].nets.iter().any(|n| n == net) {
                return Err(format!("except={net}: the net is not in the class {name} (nets=...)"));
            }
            let point = |key: &str| -> Result<pcb_core::Point, String> {
                let v = opt(&kv, key).ok_or_else(|| format!("except={net} needs from=X,Y to=X,Y"))?;
                let (x, y) = v.split_once(',').ok_or_else(|| format!("{key}={v}: use X,Y in mm"))?;
                Ok(pcb_core::Point::new(num(x)?, num(y)?))
            };
            let (a, b) = (point("from")?, point("to")?);
            let mut e = pcb_core::WidthException { net: net.to_string(), a, b, width: 0.0 };
            let along: Vec<usize> = (0..board.tracks.len()).filter(|&i| e.covers(&board.tracks[i])).collect();
            e.width = match opt(&kv, "except_width") {
                Some(w) => {
                    let w = num(w)?;
                    if w + 1e-9 < floor.min_track_width {
                        return Err(format!("except_width={w}: thinner than the board's minimum track width {} mm", floor.min_track_width));
                    }
                    for &i in &along {
                        board.tracks[i].width = w;
                    }
                    w
                }
                None => along.first().map(|&i| board.tracks[i].width).ok_or("no track lies along from..to: give except_width=mm")?,
            };
            board.net_classes[k].width_exceptions.push(e);
        }
        let c = &board.net_classes[k];
        let mut answer = class_json(c);
        let gaps: Vec<Value> = board.class_gaps.iter().filter(|g| &g.a == name || &g.b == name).map(|g| json!({"with": if &g.a == name { &g.b } else { &g.a }, "clearance": g.clearance})).collect();
        answer["gaps"] = json!(gaps);
        Ok(obj(answer))
    }

    pub(super) fn board_drc(&mut self, _rest: &[String]) -> Res {
        let board = self.board_mut()?;
        let rows = |v: &[pcb_core::drc::Violation]| v.iter().take(60).map(|x| json!({"message": x.message, "at": [x.at.x, x.at.y]})).collect::<Vec<Value>>();
        let (v, kept) = pcb_core::drc::split_accepted(board, pcb_core::drc::check_final(board));
        // (not rules of the fab, so not counted: what goes wrong while the parts are soldered in an oven)
        let mut solder = pcb_core::drc::via_in_pad_checks(board);
        solder.extend(pcb_core::drc::tombstone_checks(board));
        let (solder, kept2) = pcb_core::drc::split_accepted(board, solder);
        let list = rows(&v);
        Ok(obj(json!({"violations": v.len(), "shown": list.len(), "list": list, "soldering": rows(&solder), "accepted": kept.len() + kept2.len()})))
    }

    /// `board accept WORDS reason="..." [fab=ID]`: every finding of `board drc` and `board check` whose message has the words leaves their
    /// lists and counts; `board accept clear [WORDS]` puts them back; without words, the list.
    pub(super) fn board_accept(&mut self, rest: &[String]) -> Res {
        let usage = "board accept WORDS reason=\"...\" [at=x,y] [fab=jlcpcb|pcbway|oshpark|standard] | board accept clear [WORDS] | board accept   (WORDS: a part of the finding's message as board drc / board check say it; at: only the finding within 0.5 mm)";
        let (pos, kv) = options(rest);
        let fab = opt(&kv, "fab").map(|id| pcb_core::fab::preset(id).ok_or_else(|| format!("unknown fab '{id}'   {usage}"))).transpose()?;
        let board = self.board_mut()?;
        let clear = pos.first().is_some_and(|w| w.eq_ignore_ascii_case("clear"));
        let words = pos[usize::from(clear)..].join(" ");
        let mut changed = 0;
        if clear {
            let n = board.accepted.len();
            board.accepted.retain(|a| !a.message.contains(&words));
            changed = n - board.accepted.len();
        } else if !words.is_empty() {
            let note = opt(&kv, "reason").map(str::trim).filter(|r| !r.is_empty()).ok_or_else(|| format!("why may it stay? give reason=\"...\"   {usage}"))?;
            let at = opt(&kv, "at")
                .map(|s| s.split_once(',').and_then(|(x, y)| Some(pcb_core::Point::new(x.trim().parse().ok()?, y.trim().parse().ok()?))).ok_or_else(|| format!("at={s}: two numbers (mm) are needed")))
                .transpose()?;
            let found: Vec<_> = pcb_core::fab::preflight(board, fab).into_iter().flat_map(|c| c.findings).filter(|x| x.message.contains(&words) && at.is_none_or(|p| p.dist(x.at) <= 0.5)).collect();
            if found.is_empty() {
                return Err(format!("no finding has '{words}' in its message: see board drc and board check"));
            }
            changed = found.len();
            found.iter().for_each(|x| pcb_core::drc::accept(board, x, note));
        }
        let list: Vec<Value> = board.accepted.iter().map(|a| json!({"message": a.message, "at": [a.at.x, a.at.y], "reason": a.note})).collect();
        Ok(obj(json!({"changed": changed, "accepted": list})))
    }

    pub(super) fn board_quality(&mut self, rest: &[String]) -> Res {
        // board quality [top=10] [sort=bends|vias|detour|length|segments] [net=A,B] [poured=1]: how the wiring looks, as numbers (see `status` for the
        // summary), and the nets that look worst: the bends and the vias, how much longer a net is than its shortest tree (`detour`),
        // and the layers it runs on. A person's route keeps these low; the router does not mind.
        let (_, kv) = options(rest);
        let top = opt(&kv, "top").and_then(|v| v.parse::<usize>().ok()).unwrap_or(10);
        let sort = opt(&kv, "sort").unwrap_or("bends").to_string();
        let only: Option<Vec<String>> = opt(&kv, "net").map(|l| l.split(',').map(|s| s.trim().to_string()).collect());
        let board = self.board_mut()?;
        let (q, mut nets) = pcb_core::quality::measure(board);
        nets.retain(|n| only.as_ref().is_none_or(|o| o.contains(&n.net)));
        // the nets a pour carries are wired with a via at each pad, not as one tree: their bends and vias say little, and the "detour" none
        let poured: Vec<String> = board.zones.iter().map(|z| z.net.clone()).collect();
        let hide_poured = only.is_none() && opt(&kv, "poured") != Some("1");
        if hide_poured {
            nets.retain(|n| !poured.contains(&n.net));
        }
        let key = |n: &pcb_core::quality::NetQuality| -> f64 {
            match sort.as_str() {
                "vias" => n.vias as f64,
                "detour" => n.detour().unwrap_or(0.0),
                "length" => n.length,
                "segments" => n.segments as f64,
                _ => n.bends as f64,
            }
        };
        nets.sort_by(|a, b| key(b).total_cmp(&key(a)).then(a.net.cmp(&b.net)));
        let rows: Vec<Value> = nets
            .iter()
            .take(top)
            .map(|n| json!({"net": n.net, "pads": n.pads, "length_mm": r1(n.length), "detour": n.detour().map(|d| (d * 100.0).round() / 100.0), "vias": n.vias, "bends": n.bends, "segments": n.segments, "by_layer_mm": n.by_layer.iter().map(|(l, v)| (l.clone(), r1(*v))).collect::<std::collections::BTreeMap<_, _>>()}))
            .collect();
        Ok(obj(json!({"quality": quality_json(&q), "worst": rows, "sort": sort})))
    }

    pub(super) fn board_status(&mut self, _rest: &[String]) -> Res {
        let board = self.board_mut()?;
        let wires = pcb_core::ratsnest::open_connections(board);
        let unrouted = wires.len();
        // the open connections per net, so that one sees which nets are left without a `board net` for each
        let mut open: std::collections::BTreeMap<&str, usize> = Default::default();
        for w in &wires {
            *open.entry(w.net.as_str()).or_default() += 1;
        }
        let drc = pcb_core::drc::split_accepted(board, pcb_core::drc::check_final(board)).0.len();
        let (q, _) = pcb_core::quality::measure(board);
        Ok(obj(json!({"parts": board.parts.len(), "pads": board.pads.len(), "tracks": board.tracks.len(), "vias": board.vias.len(), "unrouted": unrouted, "open_nets": open, "drc_violations": drc, "quality": quality_json(&q)})))
    }

    pub(super) fn board_currents(&mut self, rest: &[String]) -> Res {
        let (words, kv) = options(rest);
        let widen = words.iter().any(|w| w.eq_ignore_ascii_case("widen"));
        let use_tran = words.iter().any(|w| w.eq_ignore_ascii_case("tran"));
        // `declared`: keep the currents the board already has (from the table of requirements or by hand) and only look at the widths,
        // so a circuit whose DC does not converge can still be widened
        let declared = words.iter().any(|w| w.eq_ignore_ascii_case("declared"));
        let c = if declared { None } else { Some(self.circuit()?) };
        let mut stats: Vec<Value> = vec![];
        let currents = if declared {
            vec![]
        } else if use_tran {
            let c = c.as_ref().unwrap();
            let tr = self.last_tran.as_ref().ok_or("board currents tran: run 'tran' first (the current is read from its result)")?;
            let from = opt(&kv, "from").map(|f| f.parse::<f64>().ok().filter(|v| (0.0..0.95).contains(v)).ok_or("from=F is the part of the run to skip, 0 to 0.9 (default 0.5: the second half, without the start-up)")).transpose()?.unwrap_or(0.5);
            let st = sim_core::net_currents_tran(c, tr, from);
            let r3 = |x: f64| (x * 1e3).round() / 1e3;
            stats = st
                .iter()
                .map(|s| json!({"net": s.net, "rms": r3(s.rms), "burst_rms_10ms": r3(s.burst_rms), "peak": r3(s.peak), "spiky": s.spiky()}))
                .collect();
            // the RMS of the settled part is what the copper heats with; the peak is only shown
            st.iter().map(|s| (s.net.clone(), s.rms)).collect::<Vec<_>>()
        } else {
            let c = c.as_ref().unwrap();
            let dc = sim_core::dc_op(c).map_err(|e| e.to_string())?;
            sim_core::net_currents(c, &dc)
        };
        let board = self.board_mut()?;
        let n = if declared { 0 } else { pcb_core::current::set_net_currents(board, &currents) };
        let spec = pcb_core::current::CopperSpec::default();
        let conn = pcb_core::drc::connectivity(board);
        let mut widened = 0;
        if widen {
            let thin: Vec<(String, f64)> = pcb_core::current::net_widths(board, &conn, &spec).into_iter().filter(|w| w.too_thin()).map(|w| (w.net, pcb_core::current::round_up_width(w.needed))).collect();
            for (net, width) in thin {
                widened += pcb_core::current::widen_net(board, &conn, &net, width);
            }
        }
        let conn = pcb_core::drc::connectivity(board);
        let mut widths = pcb_core::current::net_widths(board, &conn, &spec);
        widths.sort_by(|a, b| b.amps.partial_cmp(&a.amps).unwrap());
        let list: Vec<Value> = widths
            .iter()
            .map(|w| json!({"net": w.net, "amps": (w.amps * 1e4).round() / 1e4, "needed_mm": pcb_core::current::round_up_width(w.needed), "thinnest_mm": w.thinnest, "too_thin": w.too_thin()}))
            .collect();
        let source = if use_tran { "RMS of the settled part of the last 'tran' (time-weighted); 'stats' also has the largest 10 ms burst RMS and the peak, which are not used. spiky:true = peak above 10x RMS, a start-up surge or a spike that a real source would limit" } else { "the DC operating point" };
        Ok(obj(json!({"nets": n, "widened_tracks": widened, "list": list, "stats": stats,
            "note": format!("Currents are from {source} (half the sum of the terminal currents on each net), widths from IPC-2221 at +10 C on 35 um outer copper. 'board currents [tran] widen' thickens the thin tracks; run 'board drc' after, then 'board postlayout on' to see the effect.")})))
    }

    pub(super) fn board_postlayout(&mut self, rest: &[String]) -> Res {
        let on = match rest.first().map(|w| w.to_ascii_lowercase()).as_deref() {
            Some("on") => true,
            Some("off") => false,
            _ => return Err("board postlayout on|off  (on: dc/tran/ac/noise add the copper resistance of the routed board in series with each pad)".into()),
        };
        let board = self.board_mut()?;
        let spec = pcb_core::irdrop::IrSpec::default();
        let mut w = pcb_core::irdrop::wiring_resistances(board, &spec);
        let couplings = pcb_core::irdrop::wiring_couplings(&w, &spec);
        let strongest: Vec<Value> = couplings.iter().take(5).map(|c| json!({"pads": [format!("{}.{}", c.a.0, c.a.1), format!("{}.{}", c.b.0, c.b.1)], "k": (c.k * 1e3).round() / 1e3})).collect();
        w.sort_by(|a, b| b.ohm.partial_cmp(&a.ohm).unwrap());
        let list: Vec<Value> = w.iter().take(10).map(|x| json!({"net": x.net, "pad": format!("{}.{}", x.refdes, x.pin), "milliohm": (x.ohm * 1e6).round() / 1e3, "nanohenry": (x.henry * 1e10).round() / 10.0, "picofarad": (x.farad * 1e13).round() / 10.0})).collect();
        // pads=RS1,RNA.1,Q1: the resistance, inductance and capacitance of those pads (a part name takes all its pads)
        let wanted: Vec<String> = opt(&options(rest).1, "pads").map(|v| v.split(',').map(|x| x.trim().to_ascii_uppercase()).collect()).unwrap_or_default();
        let picked: Vec<Value> = w
            .iter()
            .filter(|x| wanted.iter().any(|q| *q == x.refdes.to_ascii_uppercase() || *q == format!("{}.{}", x.refdes, x.pin).to_ascii_uppercase()))
            .map(|x| json!({"net": x.net, "pad": format!("{}.{}", x.refdes, x.pin), "milliohm": (x.ohm * 1e6).round() / 1e3, "nanohenry": (x.henry * 1e10).round() / 10.0}))
            .collect();
        self.post_layout = on;
        self.last_dc = None;
        self.last_tran = None;
        self.last_ac = None;
        Ok(obj(json!({"postlayout": on, "pads_with_resistance": w.len(), "pads": picked, "largest": list, "couplings": couplings.len(), "strongest_couplings": strongest,
            "note": "Resistance and inductance are measured from each net's supply pad (a connector if there is one) through tracks, vias and pours; unrouted nets add nothing, so run 'board route' first. The inductance is per pad, and so is the capacitance (the copper over a pour, taken as ground: 'picofarad', a flat estimate within about 10 %, neighbouring traces not counted; with the inductance it makes a long trace ring); 'couplings' counts the magnetic coupling (k) between wires of different nets, which lowers the loop inductance of a supply trace and its close return (V(REF.PIN.wire) probes the pin). Both show in ac and fast tran, not in dc."})))
    }

    /// `board heatmap [temp=27] [standing] [alt=M] [cell=MM]`: the board's temperature map (H7) from the schematic's self-heating powers.
    pub(super) fn board_heatmap(&mut self, rest: &[String]) -> Res {
        let usage = "board heatmap [temp=27] [guess=NET=V,...] [standing] [alt=M] [cell=MM] [case=W,D,TOP,BOTTOM[,WALL][,alu]] [tran=SECONDS [power=circuit [repeat=1]]] [emf=NET_A,NET_B [metal=solder|kovar|manganin]]   (emf = the thermal EMF of a µV measurement's two sense nets: each part on both nets, the temperature of its pads on each and the voltage that makes; case = the board in a closed case: inside width and depth, the room above and below the board, the wall (2 mm) in mm, ABS resin or alu (anodised aluminium); the case's air and walls warm by the heat, and the board sits in that; tran = also the board warming up from the moment the parts are switched on: its heat capacity, time constant and each part's temperature at some moments; power=circuit drives it with each part's power over time from the last 'heattran' run (parts it did not run keep their steady power), repeat=1 repeats that run's power with its length as the period (a PWM) instead of holding its last value; the board's temperature on a grid from the parts' self-heating power: copper spreads the heat, both faces give it to the air by natural convection and radiation; standing = the board on an edge, alt = height above the sea in metres, cell = grid pitch in mm, 0.5 by default)";
        let (pos, kv) = options(rest);
        let num = |k: &str, d: f64| opt(&kv, k).map_or(Ok(d), |s| sim_core::parse_value(s).filter(|x| x.is_finite()).ok_or_else(|| format!("{k}={s} is not a number
{usage}")));
        let spec = pcb_core::thermal::ThermalSpec {
            ambient_c: num("temp", 27.0)?,
            orientation: if pos.iter().any(|w| w.eq_ignore_ascii_case("standing")) { pcb_core::thermal::Orientation::Standing } else { pcb_core::thermal::Orientation::Flat },
            altitude_m: num("alt", 0.0)?,
            cell_mm: num("cell", 0.0)?,
            ..Default::default()
        };
        let mut c = self.circuit()?;
        if let Some(g) = opt(&kv, "guess") {
            crate::build::apply_guess(&mut c, g)?;
        }
        let heaters = sim_core::heaters_from_schematic(&self.sch, &c, &Default::default());
        let r = sim_core::self_heat(&c, &heaters, spec.ambient_c).map_err(|e| e.to_string())?;
        // the parts of every sheet: a heater on a sheet not being edited is looked up there too
        let flat = self.sch.flat();
        let sources: Vec<pcb_core::thermal::HeatSource> = r
            .parts
            .iter()
            .filter(|p| p.power > 1e-9)
            .filter_map(|p| {
                let comp = flat.components.iter().find(|x| x.refdes == p.name)?;
                let mut s = pcb_core::thermal::HeatSource::new(&p.name, p.power, sim_core::own_theta(comp), sim_core::theta_jc(comp).0, comp.heatsink);
                s.cth = comp.cth;
                Some(s)
            })
            .collect();
        let case = match opt(&kv, "case") {
            None => None,
            Some(text) => {
                let words: Vec<&str> = text.split(',').map(str::trim).collect();
                let nums: Vec<f64> = words.iter().filter_map(|w| w.parse::<f64>().ok()).collect();
                if nums.len() < 4 {
                    return Err(format!("case={text}: write W,D,TOP,BOTTOM[,WALL][,alu] in mm
{usage}"));
                }
                Some(pcb_core::case_heat::CaseHeat {
                    inner_w: nums[0],
                    inner_d: nums[1],
                    top_mm: nums[2],
                    bottom_mm: nums[3],
                    wall_mm: nums.get(4).copied().unwrap_or(2.0),
                    material: if words.iter().any(|w| w.eq_ignore_ascii_case("alu")) { pcb_core::case_heat::CaseMaterial::Aluminium } else { pcb_core::case_heat::CaseMaterial::Plastic },
                })
            }
        };
        // power=circuit: the last heattran run's power over time, on the parts it ran (a part only pulsed is added)
        let circuit = opt(&kv, "power").is_some_and(|p| p.eq_ignore_ascii_case("circuit"));
        let repeat = opt(&kv, "repeat").is_some_and(|r| r == "1");
        let mut driven = sources.clone();
        if circuit {
            let (time, powers) = self.last_heat_power.clone().ok_or("power=circuit: run 'heattran TSTOP parts=...' first (its power over time drives the board)")?;
            for (name, p) in powers {
                let profile: Vec<(f64, f64)> = time.iter().copied().zip(p).collect();
                match driven.iter_mut().find(|s| s.refdes == name) {
                    Some(s) => {
                        s.profile = profile;
                        s.repeat = repeat;
                    }
                    None => {
                        let Some(comp) = flat.components.iter().find(|x| x.refdes == name) else { continue };
                        let mut s = pcb_core::thermal::HeatSource::new(&name, 0.0, sim_core::own_theta(comp), sim_core::theta_jc(comp).0, comp.heatsink);
                        s.cth = comp.cth;
                        s.profile = profile;
                        s.repeat = repeat;
                        driven.push(s);
                    }
                }
            }
        }
        if sources.is_empty() && !circuit {
            return Err("no part gives off heat: run 'heat' to see the self-heating of the schematic".into());
        }
        let tran = opt(&kv, "tran").map(|s| sim_core::parse_value(s).filter(|x| *x > 0.0 && x.is_finite()).ok_or_else(|| format!("tran={s}: a time in seconds above zero
{usage}"))).transpose()?;
        let board = self.board_mut()?;
        let t0 = std::time::Instant::now();
        // the parts with real power that warm each other noticeably, with a distance to keep them apart
        let top = sources.iter().map(|s| s.power).fold(0.0, f64::max);
        let mut hot: Vec<pcb_core::thermal::HeatSource> = sources.iter().filter(|s| s.power >= 1e-3 && s.power >= 0.01 * top).cloned().collect();
        hot.sort_by(|a, b| b.power.total_cmp(&a.power));
        hot.truncate(sim_core::BOARD_HEATERS_MAX);
        let copper = board.stackup.copper_um;
        // every source one of them: the matrix's own map is the map (one solve for both)
        let mut case_air = None;
        let (m, found) = if let Some(case) = &case {
            let (map, air) = pcb_core::case_heat::thermal_map_in_case(board, &sources, &[], copper, &spec, case)?;
            let inside = pcb_core::thermal::ThermalSpec { ambient_c: air.board_ambient_c, gap_top_mm: case.top_mm, gap_bottom_mm: case.bottom_mm, ..spec };
            let found = if hot.len() >= 2 { pcb_core::thermal::hot_pairs(board, &hot, copper, &inside)? } else { vec![] };
            case_air = Some(air);
            (map, found)
        } else if hot.len() == sources.len() && !hot.is_empty() {
            let (r, map) = pcb_core::thermal::thermal_matrix(board, &hot, copper, &spec)?;
            let found = pcb_core::thermal::hot_pairs_with(board, &hot, &r, &map, copper, &spec)?;
            (map, found)
        } else {
            let map = pcb_core::thermal::thermal_map(board, &sources, copper, &spec)?;
            let found = if hot.len() >= 2 { pcb_core::thermal::hot_pairs(board, &hot, copper, &spec)? } else { vec![] };
            (map, found)
        };
        // N5: the thermal EMF of the two sense nets of a µV measurement, on this map
        let emf = match opt(&kv, "emf") {
            None => Value::Null,
            Some(nets) => {
                let (a, b) = nets.split_once(',').ok_or_else(|| format!("emf={nets}: two nets with a comma (emf=SENSE_P,SENSE_N)
{usage}"))?;
                let metal = opt(&kv, "metal").unwrap_or("solder");
                let k = ["solder", "kovar", "manganin"].iter().position(|m| m.eq_ignore_ascii_case(metal)).ok_or_else(|| format!("metal={metal}: solder, kovar or manganin
{usage}"))?;
                let sv = pcb_core::thermal_emf::SEEBECK_PAIRS[k].1;
                let c = pcb_core::thermal_emf::thermal_emf(board, &m, a.trim(), b.trim(), sv)?;
                json!({"net_a": c.net_a, "net_b": c.net_b, "seebeck_uv_per_k": sv * 1e6, "worst_uv": c.worst * 1e6,
                    "parts": c.parts.iter().map(|p| json!({"part": p.refdes, "t_a_c": p.t_a, "t_b_c": p.t_b, "emf_uv": p.emf * 1e6})).collect::<Vec<Value>>()})
            }
        };
        let pairs: Vec<Value> = found
            .iter()
            .map(|p| json!({"a": p.a, "b": p.b, "dist_mm": p.dist_mm, "a_from_b_k": p.a_from_b, "b_from_a_k": p.b_from_a, "rise_a_k": p.rise_a, "rise_b_k": p.rise_b, "suggest_mm": p.suggest_mm}))
            .collect();
        let (t, at) = m.hottest();
        let parts: Vec<Value> = m
            .parts
            .iter()
            .map(|p| {
                let own = r.parts.iter().find(|x| x.name == p.refdes).map(|x| x.temp_c);
                json!({"part": p.refdes, "power_w": p.power, "junction_c": p.junction, "pads_c": p.pad_temp, "pads_max_c": p.pad_max, "self_heat_c": own})
            })
            .collect();
        let warm_up = match tran {
            Some(end) => {
                let tr = match (&case, &case_air) {
                    (Some(c), Some(air)) => {
                        let inside = pcb_core::thermal::ThermalSpec { ambient_c: air.board_ambient_c, gap_top_mm: c.top_mm, gap_bottom_mm: c.bottom_mm, ..spec };
                        pcb_core::case_heat::transient_in_case(pcb_core::thermal::thermal_transient(board, &driven, &[], board.stackup.copper_um, &inside, end, 8)?, air, spec.ambient_c)
                    }
                    _ => pcb_core::thermal::thermal_transient(board, &driven, &[], board.stackup.copper_um, &spec, end, 8)?,
                };
                let moments: Vec<Value> = tr
                    .frames
                    .iter()
                    .map(|(t, _)| {
                        let k = tr.times.iter().position(|x| (x - t).abs() < 1e-9 * t.max(1.0)).unwrap_or(tr.times.len() - 1);
                        json!({"t_s": t, "parts": tr.parts.iter().map(|(n, v)| json!({"part": n, "junction_c": v[k]})).collect::<Vec<Value>>()})
                    })
                    .collect();
                json!({"end_s": end, "board_heat_capacity_j_per_k": tr.board_cth, "board_time_constant_s": tr.board_tau, "moments": moments, "driven_by_circuit": driven.iter().filter(|s| !s.profile.is_empty()).map(|s| s.refdes.clone()).collect::<Vec<_>>(), "repeat": repeat})
            }
            None => Value::Null,
        };
        let case_out = case_air.as_ref().map(|a| json!({"power_w": a.power, "air_c": a.air_c, "wall_c": a.wall_c, "board_ambient_c": a.board_ambient_c, "r_air_k_per_w": a.r_air, "r_wall_k_per_w": a.r_wall, "r_out_k_per_w": a.r_out, "h_in_w_m2k": a.h_in, "h_out_w_m2k": a.h_out, "heat_capacity_j_per_k": a.cth, "time_constant_s": a.tau}));
        Ok(obj(json!({"case": case_out, "warm_up": warm_up, "hottest_c": t, "hottest_at": [at.x, at.y], "ambient_c": m.ambient_c, "h_top_w_m2k": m.h_top, "h_bottom_w_m2k": m.h_bottom, "cell_mm": m.grid.d, "cells": m.grid.w * m.grid.h, "layers": m.layers.len(), "rounds": m.rounds, "ms": t0.elapsed().as_secs_f64() * 1e3, "parts": parts, "hot_pairs": pairs, "thermal_emf": emf,
            "note": "thermal_emf (emf=A,B): each part on both nets, the mean temperature of its pads on each and seebeck × the difference; worst_uv adds their sizes (their signs depend on the metals and the way round the loop). A guide (about ±20-30 %): natural convection and radiation from both faces, no forced air or neighbours' shading. junction_c is the part's inside, through θjc to the copper under its pads and through its body to the air; self_heat_c is the schematic's self-heating with θ alone, to compare. hot_pairs: parts that get at least 3 K and 15 % of their rise from each other through the board, with suggest_mm, a distance (pad centre to centre) where that falls to half (a guide from the board's heat spreading length); 'req apart NAME a=A b=B min=MM' keeps them apart as a requirement."})))
    }

    pub(super) fn board_check(&mut self, rest: &[String]) -> Res {
        // the same pre-order check as the app's "発注の準備"
        let (_, kv) = options(rest);
        let fab = match opt(&kv, "fab") {
            Some(id) => Some(pcb_core::fab::preset(id).ok_or_else(|| format!("unknown fab '{id}' (use one of: {})", pcb_core::fab::PRESETS.iter().map(|p| p.id).collect::<Vec<_>>().join(", ")))?),
            None => None,
        };
        let (parts, nets) = self.netlist_of();
        let (unfitted, mpn) = (self.sch.unfitted(), self.sch.maker_numbers());
        let board = self.board_mut()?;
        let mut checks = pcb_core::fab::preflight(board, fab);
        // a board that no longer matches the schematic (nothing to compare before the first import or without a schematic)
        if !board.parts.is_empty() && !parts.is_empty() {
            let mut d = pcb_core::netlist::diff(board, &parts, &nets);
            for r in pcb_core::netlist::build_changes(board, &unfitted, &mpn) {
                if !d.changed.contains(&r) {
                    d.changed.push(r);
                }
            }
            if !d.is_empty() {
                checks.insert(0, pcb_core::fab::schematic_sync_check(&d.summary(), d.blocking()));
            }
        }
        use pcb_core::fab::Level;
        let count = |l: Level| checks.iter().filter(|c| c.level == l).count();
        let name = |l: Level| match l {
            Level::Ok => "ok",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        };
        // what is fine is only counted; the rest comes with its reason and where it is
        let list: Vec<Value> = checks
            .iter()
            .filter(|c| c.level != Level::Ok)
            .map(|c| {
                let mut v = json!({"level": name(c.level), "title": c.title, "detail": c.detail});
                if let Some(at) = c.at {
                    v["at"] = json!([(at.x * 100.0).round() / 100.0, (at.y * 100.0).round() / 100.0]);
                    v["places"] = json!(1 + c.also.len());
                }
                if c.findings.len() > 1 {
                    v["findings"] = json!(c.findings.iter().take(60).map(|x| json!({"message": x.message, "at": [(x.at.x * 100.0).round() / 100.0, (x.at.y * 100.0).round() / 100.0]})).collect::<Vec<_>>());
                }
                v
            })
            .collect();
        let (errors, warnings) = (count(Level::Error), count(Level::Warn));
        Ok(obj(json!({"ready": pcb_core::fab::ready(&checks), "fab": fab.map(|f| f.id), "ok": count(Level::Ok), "info": count(Level::Info), "warnings": warnings, "errors": errors, "list": list,
            "note": "ready:false means at least one error; fix those first (warnings can be ordered but are probably not what was meant). The numbers of the fab presets are a guide: look at the fab's own page before ordering. Add fab=jlcpcb|pcbway|oshpark|standard to also check that fab's minimums and price tier."})))
    }
}
