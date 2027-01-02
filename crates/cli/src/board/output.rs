//! Board commands that save, open or write files: save, open, shopping, svg, assembly, case, dxf_import, dxf, fab.

use super::*;

impl Session {
    pub(super) fn board_save(&mut self, rest: &[String]) -> Res {
        let f = rest.first().ok_or("board save FILE.pcbjson")?;
        let board = self.board_mut()?;
        let text = serde_json::to_string_pretty(&*board).map_err(|e| e.to_string())?;
        std::fs::write(f, text).map_err(|e| format!("{f}: {e}"))?;
        Ok(obj(json!({"file": f})))
    }

    pub(super) fn board_open(&mut self, rest: &[String]) -> Res {
        let f = rest.first().ok_or("board open FILE.pcbjson")?;
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let mut board = serde_json::from_str::<Board>(&text).map_err(|e| format!("{f}: {e}"))?;
        board.migrate_finish_exclude();
        self.board = Some(board);
        Ok(obj(json!({"file": f})))
    }

    pub(super) fn board_shopping(&mut self, rest: &[String]) -> Res {
        // board shopping [boards=N] [spare=0] [file=PATH]: what to buy, with each shop's part number or a search link
        let (_, kv) = options(rest);
        let boards: usize = opt(&kv, "boards").map(|v| v.parse().map_err(|_| format!("boards={v}: a whole number is needed"))).transpose()?.unwrap_or(1);
        let spare_on = opt(&kv, "spare") != Some("0");
        let board = self.board_mut()?;
        let lines: Vec<Value> = pcb_core::shops::lines(board)
            .iter()
            .map(|l| {
                let mut shops = serde_json::Map::new();
                for (shop, s) in pcb_core::shops::SHOPS.iter().zip(&l.sources) {
                    shops.insert(shop.id.to_string(), match s {
                        pcb_core::shops::Source::Code { number, url } => json!({"number": number, "url": url}),
                        pcb_core::shops::Source::Search { url } => json!({"search": url}),
                    });
                }
                {
                let (need, spare) = (l.qty * boards.max(1), if spare_on { l.spare(boards) } else { 0 });
                json!({"value": l.value, "footprint": l.footprint, "refdes": l.refdes, "qty": need, "spare": spare, "buy": need + spare, "maker": l.mpn.maker, "mpn": l.mpn.number, "fields": l.mpn.fields, "shops": shops})
            }
            })
            .collect();
        let mut answer = json!({"boards": boards.max(1), "spare_rule": "chip R/C/L/LED: 2 or a tenth of the total, whichever is more (spare=0 turns it off); other parts none", "lines": lines, "note": "qty = pieces the boards need, buy = qty + spare. number = the shop's own part number (checked against the shop before use); search = a link to the shop's search page, because the number is not known"});
        if let Some(f) = opt(&kv, "file") {
            std::fs::write(f, pcb_core::shops::purchase_csv(board, boards, spare_on)).map_err(|e| format!("{f}: {e}"))?;
            answer["file"] = json!(f);
        }
        Ok(obj(answer))
    }

    pub(super) fn board_svg(&mut self, rest: &[String]) -> Res {
        let (pos, kv) = options(rest);
        let f = pos.first().ok_or("board svg FILE.svg [side=top|bottom|inner1...] [silk=0]   (a vector picture of one side, from the Gerber data; the bottom is seen from below)")?;
        let side = match opt(&kv, "side").unwrap_or("top").to_ascii_lowercase().as_str() {
            "top" => pcb_core::Side::Top,
            "bottom" => pcb_core::Side::Bottom,
            s => match s.strip_prefix("inner").and_then(|k| k.parse::<u8>().ok()) {
                Some(k) => pcb_core::Side::Inner(k),
                None => return Err(format!("side={s}: write top, bottom or inner1, inner2 ...")),
            },
        };
        let silk = opt(&kv, "silk") != Some("0");
        let board = self.board_mut()?;
        let svg = pcb_core::svg::board_svg(board, &pcb_core::svg::SvgOpts { side, silk })?;
        std::fs::write(f, &svg).map_err(|e| format!("{f}: {e}"))?;
        Ok(obj(json!({"file": f, "side": format!("{side:?}"), "bytes": svg.len()})))
    }

    /// `board printcheck FILE.svg [side=top|bottom]`: the full-size print to try the real parts on (X4).
    pub(super) fn board_print_check(&mut self, rest: &[String]) -> Res {
        let (pos, kv) = options(rest);
        let f = pos.first().ok_or("board printcheck FILE.svg [side=top|bottom]   (the pads and holes at full size with a 50 mm scale, to print at 100 % and try the parts on)")?;
        let side = match opt(&kv, "side").unwrap_or("top") {
            "top" => pcb_core::Side::Top,
            "bottom" => pcb_core::Side::Bottom,
            s => return Err(format!("side={s}: top か bottom")),
        };
        let board = self.board_mut()?;
        let svg = pcb_core::print_check::print_check_svg(board, side)?;
        std::fs::write(f, &svg).map_err(|e| format!("{f}: {e}"))?;
        Ok(obj(json!({"file": f, "side": format!("{side:?}"), "bytes": svg.len(), "ruler_mm": pcb_core::print_check::RULER_MM})))
    }

    /// The order of hand soldering (lowest first) with the orientation marks, and with a file the printable sheet (B3).
    pub(super) fn board_assembly(&mut self, rest: &[String]) -> Res {
        let (pos, _) = options(rest);
        let board = self.board_mut()?;
        let order = pcb_core::assembly_sheet::fitting_order(board);
        let parts: Vec<Value> = order
            .iter()
            .map(|f| json!({"refdes": f.refdes, "value": f.value, "kind": f.kind, "height_mm": (f.height * 10.0).round() / 10.0, "mark": f.mark.map(|(m, _)| m.label()), "bottom": f.bottom}))
            .collect();
        let mut answer = json!({"parts": parts, "note": "lowest body first (the board lies flat while each part is soldered); mark = which pin carries the orientation mark"});
        if let Some(f) = pos.first() {
            let svg = pcb_core::assembly_sheet::assembly_svg(board, &[])?;
            std::fs::write(f, &svg).map_err(|e| format!("{f}: {e}"))?;
            answer["file"] = json!(f);
        }
        Ok(obj(answer))
    }

    pub(super) fn board_case(&mut self, rest: &[String]) -> Res {
        let (_, kv) = options(rest);
        let num = |k: &str| opt(&kv, k).map(|s| sim_core::parse_value(s).filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| format!("{k}={s} is not a size in mm (zero or more)"))).transpose();
        let spec = pcb_core::case::CaseSpec { inner_w: num("w")?.unwrap_or(0.0), inner_d: num("d")?.unwrap_or(0.0), top: num("top")?.unwrap_or(0.0), bottom: num("bottom")?.unwrap_or(0.0), clearance: num("clear")?.unwrap_or(0.5), toward: pcb_core::case::Toward::parse(opt(&kv, "toward").unwrap_or("middle"))? };
        if spec.inner_w == 0.0 && spec.inner_d == 0.0 && spec.top == 0.0 && spec.bottom == 0.0 {
            return Err("board case [w=MM d=MM] [top=MM] [bottom=MM] [clear=0.5] [toward=middle|auto|left,front...] [dxf=FILE] [step=FILE [wall=2] [floor=2] [lid=2] [corner=3]]   (the inside of the case: width and depth for the floor, the room above and below the board for the parts' heights. With w and d it also answers the screw posts under the mounting holes (bottom = their height, else 5 mm) and the openings in the walls for the connectors at the edge (a maker's mesh tells which way its mouth faces), the lid's posts onto the board (with top), free places for M3 holes when the board has none; toward= puts the board against walls (auto: the walls its connectors go through); dxf= writes the case's drawing: the floor with the posts and the walls folded out with the openings, and the lid; step= builds the case itself (box and lid, posts with pilot holes, openings, rounded corners) with SolidCraft, writes its STEP and keeps it round the board as board case_step does)".into());
        }
        let board = self.board_mut()?;
        let r = pcb_core::case::check(board, &spec);
        let tall: Vec<Value> = r.too_tall.iter().map(|(p, s, h, o)| json!({"part": p, "side": format!("{s:?}"), "height_mm": h, "over_mm": o})).collect();
        let mut out = json!({"ok": r.ok(), "board_mm": [r.board_w, r.board_d], "floor_checked": r.floor_checked, "fits": r.fits, "turned_a_quarter": r.turned, "spare_mm": [r.spare_w, r.spare_d], "too_tall": tall,
            "note": "the heights of the parts are the 3D view's (a footprint's own height, else a guess by kind); the board's size is the box round its outline and parts"});
        if r.floor_checked {
            // inside the case: x along the width, y along the depth from the inner left front corner, z up from the floor
            let ins = pcb_core::case::inside(board, &spec);
            let r1 = |v: f64| (v * 100.0).round() / 100.0;
            out["posts"] = json!(ins.posts.iter().map(|p| json!({"hole": [r1(p.hole.x), r1(p.hole.y)], "at": [r1(p.at.x), r1(p.at.y)], "height_mm": p.height, "screw": p.screw, "outer_d": p.outer_d, "pilot_d": p.pilot_d, "problem": p.problem})).collect::<Vec<_>>());
            out["openings"] = json!(ins.openings.iter().map(|o| json!({"part": o.refdes, "wall": o.wall.label(), "along_mm": [r1(o.along.0), r1(o.along.1)], "along_from": o.wall.along_from(), "up_mm": [r1(o.up.0), r1(o.up.1)], "to_wall_mm": r1(o.to_wall)})).collect::<Vec<_>>());
            out["lid_posts"] = json!(ins.lid_posts.iter().map(|p| json!({"hole": [r1(p.hole.x), r1(p.hole.y)], "at": [r1(p.at.x), r1(p.at.y)], "height_mm": p.height, "outer_d": p.outer_d, "problem": p.problem})).collect::<Vec<_>>());
            out["suggested_holes"] = json!(ins.suggested_holes.iter().map(|p| [r1(p.x), r1(p.y)]).collect::<Vec<_>>());
            out["pushed"] = json!([ins.pushed.0, ins.pushed.1]);
            out["case_notes"] = json!(ins.notes);
            if let Some(f) = opt(&kv, "dxf") {
                std::fs::write(f, pcb_core::case::drawing(board, &spec)?).map_err(|e| format!("{f}: {e}"))?;
                out["dxf"] = json!(f);
            }
            // the case itself, built by SolidCraft: the STEP written, and kept round the board (as board case_step)
            if let Some(f) = opt(&kv, "step") {
                let d = pcb_core::case_shape::CaseBody::default();
                let body = pcb_core::case_shape::CaseBody { wall: num("wall")?.unwrap_or(d.wall), floor: num("floor")?.unwrap_or(d.floor), lid: num("lid")?.unwrap_or(d.lid), corner: num("corner")?.unwrap_or(d.corner) };
                let dir = std::env::temp_dir().join("ccad_case_shape");
                let (step, model) = pcb_core::case_shape::build(board, &spec, &body, &dir).ok_or("SolidCraft is not installed (it builds the case; set SOLIDCRAFT_DIR or put solidcraft-cli on the PATH)")??;
                std::fs::copy(&step, f).map_err(|e| format!("{f}: {e}"))?;
                let hits = pcb_core::case_model::collisions(board, &model);
                out["step"] = json!(f);
                out["case_collides"] = json!(hits.parts.iter().map(|i| board.parts[*i].refdes.clone()).collect::<Vec<_>>());
                out["board_collides"] = json!(hits.board);
                board.case3d = Some(model);
            }
        }
        Ok(obj(out))
    }

    /// `board case_step [FILE] [dx= dy= dz=] [rot=0..3] | off`: the case read from its STEP, placed round the board (moved by dx/dy/dz and
    /// turned by rot quarter turns from where it first stood), and what it runs into.
    pub(super) fn board_case_step(&mut self, rest: &[String]) -> Res {
        let (pos, kv) = options(rest);
        let board = self.board_mut()?;
        if pos.first().is_some_and(|p| p == "off") {
            board.case3d = None;
            return Ok(obj(json!({"case": null})));
        }
        if let Some(f) = pos.first() {
            let bytes = std::fs::read(f).map_err(|e| format!("{f}: {e}"))?;
            let name = std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            board.case3d = Some(pcb_core::case_model::CaseModel::from_step(&bytes, &name, board)?);
        }
        let Some(case) = board.case3d.as_mut() else {
            return Err("board case_step FILE.step [dx=MM dy=MM dz=MM] [rot=0..3]   (the case read from its STEP, set round the board: the middle of its box over the board's, its bottom 5 mm below the board; dx/dy/dz move it, rot turns it by quarter turns. 'board case_step' alone checks it again, 'board case_step off' takes it away)".into());
        };
        for (k, axis) in [("dx", 0), ("dy", 1), ("dz", 2)] {
            if let Some(v) = opt(&kv, k) {
                case.offset[axis] += sim_core::parse_value(v).ok_or_else(|| format!("{k}={v}: a length in mm"))?;
            }
        }
        if let Some(r) = opt(&kv, "rot") {
            case.rot = r.parse::<u8>().map_err(|_| format!("rot={r}: 0, 1, 2 or 3 quarter turns"))? % 4;
        }
        let case = case.clone();
        let board = self.board_mut()?;
        let hits = pcb_core::case_model::collisions(board, &case);
        let names: Vec<&str> = hits.parts.iter().map(|i| board.parts[*i].refdes.as_str()).collect();
        let r1 = |v: f64| (v * 100.0).round() / 100.0;
        Ok(obj(json!({"file": case.file, "triangles": case.mesh.triangles.len(), "size_mm": case.size().map(r1), "offset_mm": case.offset.map(r1), "rot": case.rot,
            "collides": names, "board_collides": hits.board, "ok": names.is_empty() && !hits.board,
            "note": "parts are checked by the shapes the 3D view draws: a box as a box, a round body as its 24-sided prism, a maker's model by its triangles; contact under 0.05 mm does not count"})))
    }

    pub(super) fn board_dxf_import(&mut self, rest: &[String]) -> Res {
        let (pos, kv) = options(rest);
        let f = pos.first().ok_or("board dxf_import FILE.dxf [layer=NAME] [origin=0]   (the outline = the biggest closed loop of lines, arcs and polylines; circles inside it become holes, and so do loops shaped as a slot along x or y; origin=0 keeps the drawing's coordinates instead of moving the lower left corner to 0,0)")?;
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let shape = pcb_core::dxf_in::read(&text, opt(&kv, "layer"))?;
        let board = self.board_mut()?;
        pcb_core::dxf_in::apply(board, &shape, opt(&kv, "origin") != Some("0"));
        let (lo, hi) = board.bounds().unwrap_or_default();
        Ok(obj(json!({"outline_points": board.outline.len(), "holes": shape.holes.len(), "slots": shape.slots.len(), "width_mm": hi.x - lo.x, "height_mm": hi.y - lo.y, "notes": shape.notes})))
    }

    pub(super) fn board_dxf(&mut self, rest: &[String]) -> Res {
        let f = rest.first().ok_or("board dxf FILE.dxf   (the outline, holes, pad drills and part boxes in mm, seen from the top, for the case's CAD)")?;
        let board = self.board_mut()?;
        std::fs::write(f, pcb_core::dxf::mechanical(board)).map_err(|e| format!("{f}: {e}"))?;
        Ok(obj(json!({"file": f, "outline_points": board.outline.len(), "holes": board.holes.len(), "parts": board.parts.len()})))
    }

    /// `board solidcraft open` / `board solidcraft picture OUT.png [view=iso] [w=1280] [h=800] [render=1]` (E8): the board's STEP opened
    /// in the SolidCraft app, or a picture of it made by SolidCraft (the app's shading from a view, or path traced with render=1).
    pub(super) fn board_solidcraft(&mut self, rest: &[String]) -> Res {
        let (pos, kv) = options(rest);
        let usage = "board solidcraft open | board solidcraft picture OUT.png [view=iso|top|front|back|left|right|bottom] [w=1280] [h=800] [render=1]   (the board's STEP, with the parts, the copper and the silkscreen, opened in the SolidCraft app; or a picture of it made by SolidCraft: its shading from the view, or path traced with render=1)";
        let board = self.board_mut()?.clone();
        let dir = std::env::temp_dir().join("ccad_solidcraft");
        match pos.first().map(String::as_str) {
            Some("open") => {
                let step = pcb_core::shape_script::open_board_in_app(&board, &dir)?;
                Ok(obj(json!({"opened": step.display().to_string()})))
            }
            Some("picture") => {
                let out = pos.get(1).ok_or(usage)?;
                let n = |k: &str, d: u32| opt(&kv, k).map_or(Ok(d), |v| v.parse::<u32>().map_err(|_| format!("{k}={v}: pixels")));
                let (w, h) = (n("w", 1280)?, n("h", 800)?);
                let render = opt(&kv, "render").is_some_and(|v| v != "0");
                pcb_core::shape_script::board_picture(&board, &dir, std::path::Path::new(out), opt(&kv, "view").unwrap_or("iso"), (w, h), render)?;
                Ok(obj(json!({"file": out, "size": [w, h], "render": render})))
            }
            _ => Err(usage.into()),
        }
    }

    pub(super) fn board_step(&mut self, rest: &[String]) -> Res {
        let f = rest.first().ok_or("board step FILE.step   (the board raised to 1.6 mm with its mounting and through-hole drills, and every part's solid as the 3D view draws it, named by designator and coloured, in mm, for the case's CAD; an assembly with the board and every part a product of its own; cylinders, round holes and slots written round, a maker's mesh as its triangles)")?;
        let board = self.board_mut()?;
        if board.outline.len() < 3 {
            return Err("the board has no outline yet (board new W H, or board dxf_import)".into());
        }
        let solids = pcb_core::step_out::solids(board);
        let names: Vec<&str> = solids.iter().map(|s| s.name.as_str()).collect();
        std::fs::write(f, pcb_core::step_out::write(board)).map_err(|e| format!("{f}: {e}"))?;
        Ok(obj(json!({"file": f, "solids": solids.len(), "faces": solids.iter().map(|s| s.faces.len()).sum::<usize>(), "names": names})))
    }

    /// The solder paste stencil: its numbers, the parts left without paste, and the openings it comes to.
    pub(super) fn board_paste(&mut self, rest: &[String]) -> Res {
        let usage = "board paste [shrink=0.05] [cover=65] [thick=0.12] [off=J1,J2] [on=J1]   (shrink: mm off each side of an opening; cover: percent of a heat pad, as small windows, 100 = all of it; thick: the steel, for the check of too small openings; off/on: parts whose pads get no paste / get it again)";
        let (pos, kv) = options(rest);
        if let Some(w) = pos.first() {
            return Err(format!("{w}?   {usage}"));
        }
        let within = |k: &str, lo: f64, hi: f64| opt(&kv, k).map(|s| sim_core::parse_value(s).filter(|x| (lo..=hi).contains(x)).ok_or_else(|| format!("{k}={s}: a number from {lo} to {hi} is needed"))).transpose();
        let (shrink, cover, thick) = (within("shrink", 0.0, 0.3)?, within("cover", 30.0, 100.0)?, within("thick", 0.05, 0.3)?);
        let board = self.board_mut()?;
        let names = |k: &str| -> Result<Vec<String>, String> {
            let v: Vec<String> = opt(&kv, k).unwrap_or("").split(',').map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect();
            v.into_iter().map(|r| board.parts.iter().find(|p| p.refdes.eq_ignore_ascii_case(&r)).map(|p| p.refdes.clone()).ok_or_else(|| format!("部品 {r} は基板にありません"))).collect()
        };
        let (off, on) = (names("off")?, names("on")?);
        let r = &mut board.rules;
        r.paste_shrink = shrink.unwrap_or(r.paste_shrink);
        r.paste_cover = cover.unwrap_or(r.paste_cover);
        r.stencil_thickness = thick.unwrap_or(r.stencil_thickness);
        board.no_paste.retain(|x| !on.contains(x) && !off.contains(x));
        board.no_paste.extend(off);
        let count = |s| pcb_core::paste::openings(board, s).len();
        let small: Vec<Value> = pcb_core::paste::too_small(board).iter().map(|o| json!({"part": board.pads[o.pad].refdes, "pin": board.pads[o.pad].pin, "area_ratio": (o.area_ratio(board.rules.stencil_thickness) * 100.0).round() / 100.0})).collect();
        Ok(obj(json!({"shrink_mm": board.rules.paste_shrink, "cover_percent": board.rules.paste_cover, "thick_mm": board.rules.stencil_thickness, "no_paste": board.no_paste, "unfitted": board.unfitted, "openings": {"top": count(pcb_core::Side::Top), "bottom": count(pcb_core::Side::Bottom)}, "too_small": small})))
    }

    /// `board panel [cols=] [rows=] [cut=vcut|bites] [gap=] [rails=none|x|y|xy] [rail=] [fiducials=] [tooling=]`: several boards in one
    /// sheet for the order; `board fab` then writes the panel's files too. Without words the panel as it is; `off` takes it away.
    pub(super) fn board_panel(&mut self, rest: &[String]) -> Res {
        use super::silk::{flag, num_of};
        use pcb_core::panel::{self, Cut};
        let usage = "board panel [cols=2] [rows=2] [cut=vcut|bites] [gap=2] [rails=none|x|y|xy] [rail=5] [fiducials=1] [tooling=2] | board panel off";
        let (pos, kv) = options(rest);
        let board = self.board_mut()?;
        match pos.first().map(String::as_str) {
            Some("off") => {
                board.panel = None;
                return Ok(obj(json!({"panel": null})));
            }
            Some(w) => return Err(format!("{w}?   {usage}")),
            None if kv.is_empty() && board.panel.is_none() => return Ok(obj(json!({"panel": null, "usage": usage}))),
            None => {}
        }
        let mut s = board.panel.clone().unwrap_or_default();
        for (k, v) in &kv {
            let v = v.as_str();
            let count = || v.parse::<usize>().map_err(|_| format!("{k}={v}: a whole number is needed"));
            let mm = || num_of(Some(v)).map(|x| x.unwrap_or_default());
            match k.as_str() {
                "cols" => s.cols = count()?,
                "rows" => s.rows = count()?,
                "cut" => s.cut = match v {
                    "vcut" => Cut::VCut,
                    "bites" => Cut::Bites,
                    _ => return Err(format!("cut={v}: vcut / bites")),
                },
                "gap" => s.gap = mm()?,
                "rail" => s.rail = mm()?,
                "tooling" => s.tooling = mm()?,
                "fiducials" => s.fiducials = flag(Some(v))?.unwrap_or(true),
                "rails" => (s.rails_x, s.rails_y) = match v {
                    "none" => (false, false),
                    "x" => (true, false),
                    "y" => (false, true),
                    "xy" => (true, true),
                    _ => return Err(format!("rails={v}: none / x (left and right) / y (bottom and top) / xy")),
                },
                _ => return Err(format!("{k}?   {usage}")),
            }
        }
        let p = panel::plan(board, &s)?;
        let out = json!({"summary": panel::summary(&s, &p), "boards": p.offsets.len(), "width": p.size.0, "height": p.size.1, "grooves": p.grooves.len(), "bites": p.bites.len(), "tooling_holes": p.tooling.len(), "fiducials": p.fiducials.len(), "warnings": p.warnings, "panel": s});
        board.panel = Some(s);
        Ok(obj(out))
    }

    pub(super) fn board_fab(&mut self, rest: &[String]) -> Res {
        let dir = std::path::Path::new(rest.first().ok_or("board fab DIR")?);
        let board = self.board_mut()?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut files = vec![];
        for (name, data) in pcb_core::export::fab_files(board).into_iter().chain(pcb_core::assembly::assembly_files(board)) {
            std::fs::write(dir.join(&name), data).map_err(|e| e.to_string())?;
            files.push(name);
        }
        let zip = pcb_core::export::zip_bytes(board).map_err(|e| e.to_string())?;
        let zip_name = format!("{}_gerber.zip", board.name);
        std::fs::write(dir.join(&zip_name), zip).map_err(|e| e.to_string())?;
        files.push(zip_name);
        if let Some(panel) = pcb_core::export::panel_package(board) {
            let (texts, zip_name, zip) = panel?;
            for (name, data) in texts.into_iter().map(|(n, t)| (n, t.into_bytes())).chain([(zip_name, zip)]) {
                std::fs::write(dir.join(&name), data).map_err(|e| e.to_string())?;
                files.push(name);
            }
        }
        Ok(obj(json!({"dir": dir.display().to_string(), "files": files})))
    }
}
