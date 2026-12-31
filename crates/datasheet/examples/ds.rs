//! Looking into a data sheet from the command line, for making a part's model from it (docs/model-policy.md):
//!
//!     cargo run -p datasheet --example ds -- text   FILE.pdf PAGE              the words of a page, line by line, with x
//!     cargo run -p datasheet --example ds -- figures FILE.pdf                  the graph captions, the curve each shows, the side of its graph
//!     cargo run -p datasheet --example ds -- plots FILE.pdf [PAGE]             the plots found by their frames (no caption needed), with a title
//!     cargo run -p datasheet --example ds -- read FILE.pdf fig=3 [curve=25] at=V1,.. [rows]   the values of a figure's curves by their
//!                                               names, [x, y] ready for a readings file; fig=WORDS of the title, or PAGE plot=N of `plots`;
//!                                               x=LO..HI y=LO..HI [xlog] [ylog]: the frame's edges, where the axes' numbers are not read
//!     cargo run -p datasheet --example ds -- axes FILE.pdf                     the axes read from the tick labels of each graph the form uses
//!     cargo run -p datasheet --example ds -- pick FILE.pdf                     the curve each graph's field would take, and the label it was taken by
//!     cargo run -p datasheet --example ds -- ocr FILE.pdf PAGE                 the words the OCR of Windows reads off the drawn page
//!     (any command) ... ocr=1                                               pages without text read by the OCR (a scanned PDF)
//!     cargo run -p datasheet --example ds -- absmax FILE.pdf                   the absolute maximum ratings read (the first part number's column)
//!     cargo run -p datasheet --example ds -- kind   FILE.pdf                   the kind of part and the part numbers it suggests
//!     cargo run -p datasheet --example ds -- fet    FILE.pdf [FAMILY]          a MOSFET's pins with no numbers printed (`lead_pins`)
//!     cargo run -p datasheet --example ds -- table  FILE.pdf SYMBOL [...]      min / typ / max, unit, conditions of a symbol
//!     cargo run -p datasheet --example ds -- labels FILE.pdf PAGE [box=x0,y0,x1,y1]   numbers on the page (tick labels)
//!     cargo run -p datasheet --example ds -- render FILE.pdf PAGE OUT.png [scale=2] [box=x0,y0,x1,y1]
//!     cargo run -p datasheet --example ds -- holes  FILE.pdf PAGE box=x0,y0,x1,y1 [pitch=MM] [words]   the holes of a PC hole layout (holes.rs; words: the OCR words)
//!     cargo run -p datasheet --example ds -- trace  FILE.pdf PAGE box=x0,y0,x1,y1 x=L1,L2 y=L1,L2 [xlog] [ylog] [rows] [abs] [keepthin] at=V1,V2,...
//!     cargo run -p datasheet --example ds -- trace  FILE.pdf PAGE box=.. x=.. y=.. follow=X:Y [to=X:Y] [n=12] [fit] [overlay=OUT.png]   follow one curve
//!     cargo run -p datasheet --example ds -- trace  FILE.pdf PAGE box=.. x=.. y=.. through=X:Y,X:Y,.. [overlay=OUT.png]   a curve through points by eye
//!     cargo run -p datasheet --example ds -- trace  FILE.pdf PAGE box=.. x=.. y=.. label="25°C" [pale]  the curve a label (or a note's marker) names
//!         (trace) ... colour=RRGGBB | pale       keep to one colour (a pale grey curve); shiftx=AT:TO | shifty=AT:TO [times]  onto a table's value
//!     cargo run -p datasheet --example ds -- colours FILE.pdf PAGE box=x0,y0,x1,y1   the colours drawn in a plot (for colour=)
//!     cargo run -p datasheet --example ds -- svg    FILE.svg [box=x0,y0,x1,y1] x=L1,L2 y=L1,L2 [xlog] [ylog] [at=..] [rows]   a chart saved as SVG
//!     cargo run -p datasheet --example ds -- grid   FILE.pdf PAGE box=x0,y0,x1,y1   the grid lines (for labels that are pictures:
//!                                                                                  then trace with xt=V@X,.. yt=V@Y,..)
//!     (trace, grid, colours) ... fig=N                 instead of PAGE and box=: the figure captioned "Figure N." (its plot's frame)
//!     (trace) ... xgrid=V1,V2,.. | xgrid=LO..HI  ygrid=..   the axis from the grid's lines and the values printed at them, in
//!                                               order (uneven values at even steps; a range spread evenly; on a log axis its decades)
//!     (trace) ... xgrid=auto  ygrid=auto            the axis from the numbers printed at it, each moved onto its grid line (labels printed
//!                                               beside their lines, an axis that ends inside a decade)
//!     (trace) ... strokes [at=V1,..] [rows] [all]   the curves the page draws as vectors, exact; without the grid and arrows unless `all`
//!     (trace) ... legend [at=V1,..]             the legend's entries (colour, name) and each named curve's values at at=
//!
//! Pages count from 1; positions are PDF points from the top left. `trace` reads a graph inside `box`: the axes from
//! the tick labels named in `x=` (the lowest of that text in the box) and `y=` (the leftmost), then the curves'
//! values at each `at=` value of the horizontal axis, from the page's picture (`datasheet::graph::curve_crossings`);
//! with `rows`, `at=` is a value of the vertical axis and the answer is where the curves are across (left to right).
//! With `follow=X:Y` (a point on a curve, in the axes' values) the one curve through it is followed to its ends
//! (`datasheet::graph::trace_curve`) and `n=` points spread along it are printed (`spread_along`), as the graph window's
//! 「曲線をたどる」 does. It says where the trace ran together with another line (`# merged ...`) and where the line
//! changes between dashed and solid (`# the line changes ...`): it stops there, as past it it would be on another curve.
//! With `to=X:Y` too, the curve between the two points: traced from both and joined where they meet. `fit` lays the
//! trace again as one smooth curve on the ink with few knots (`graph::fit_trace`); `through=` lays a smooth curve
//! through rough points by eye (the two ends and one at each bend) on the ink (`graph::fit_curve`). `overlay=` writes
//! the box of the page with the trace (blue), the curve laid on the ink (red) and the points given (blue) drawn on it.
//! Readings for the bundled parts go into `crates/part-lib/fits/*.fit.json`.

use datasheet::graph::{Axis, Graph, Tick, number_labels};
use datasheet::plot_read::{frame_lines, grid_ticks, legend, legend_crossings, plot_frame, snap_ticks};
use datasheet::{Datasheet, Rect};

/// The figure a command names: `fig=N` by its caption's number, `fig=WORDS` by words of its caption or title (all of them; the plots
/// without a caption too), `PAGE plot=N` the N-th plot of the page (`ds plots`). With the frame when it was found by it.
fn the_figure(ds: &Datasheet, args: &[String]) -> Result<Option<(datasheet::figures::Figure, Option<Rect>)>, String> {
    let page = args.get(2).and_then(|p| p.parse::<usize>().ok()).filter(|p| *p >= 1);
    if let Some(n) = arg(args, "plot") {
        let p = page.ok_or("plot=N wants the PAGE before it")?;
        let k = n.parse::<usize>().ok().filter(|k| *k >= 1).ok_or("plot=N (from 1)")?;
        let all = ds.page_plots(p - 1);
        let found = all.len();
        return all.into_iter().nth(k - 1).map(|(f, r)| Some((f, Some(r)))).ok_or_else(|| format!("plot={k}: page {p} has {found} plots (ds plots FILE lists them)"));
    }
    let Some(n) = arg(args, "fig") else { return Ok(None) };
    let figs = ds.figures();
    if let Some(f) = datasheet::plot_read::figure(&figs, n) {
        return Ok(Some((ds.whole_figure(f), None)));
    }
    let words: Vec<String> = n.to_lowercase().split_whitespace().map(str::to_string).collect();
    let is = |t: &str| {
        let t = t.to_lowercase();
        !words.is_empty() && words.iter().all(|w| t.contains(w.as_str()))
    };
    let mut hits: Vec<(datasheet::figures::Figure, Option<Rect>)> = figs.iter().filter(|f| is(&f.caption)).map(|f| (ds.whole_figure(f), None)).collect();
    if hits.is_empty() && n.chars().any(char::is_alphabetic) {
        let pages = page.map_or(0..ds.page_count(), |p| p - 1..p);
        hits = pages.flat_map(|p| ds.page_plots(p)).filter(|(f, _)| is(&f.caption)).map(|(f, r)| (f, Some(r))).collect();
    }
    match hits.len() {
        0 => Err(format!("fig={n}: no caption \"Figure {n}.\" and no title with these words (ds figures FILE, ds plots FILE)")),
        1 => Ok(hits.pop().map(Some).unwrap()),
        _ => Err(format!("fig={n}: {}: {}", hits.len(), hits.iter().map(|(f, _)| format!("p.{} \"{}\"", f.page + 1, f.caption)).collect::<Vec<_>>().join(", "))),
    }
}

/// `at` on a curve given as (x, y) in values, along its points: straight between two on the page, so in the logarithm on a log axis.
/// Every crossing (a curve that turns back has more than one).
fn crossings(values: &[(f64, f64)], at: f64, (log_x, log_y): (bool, bool)) -> Vec<f64> {
    let lx = |v: f64| if log_x { v.ln() } else { v };
    let ly = |v: f64| if log_y { v.ln() } else { v };
    let mut out: Vec<f64> = vec![];
    for w in values.windows(2) {
        let (a, b, t) = (lx(w[0].0), lx(w[1].0), lx(at));
        if a == b || (t - a) * (t - b) > 0.0 {
            continue;
        }
        let y = ly(w[0].1) + (ly(w[1].1) - ly(w[0].1)) * (t - a) / (b - a);
        let y = if log_y { y.exp() } else { y };
        if !out.iter().any(|o| (o / y - 1.0).abs() < 1e-3) {
            out.push(y);
        }
    }
    out
}

/// The page and the box of a command: `fig=N` (the figure whose caption is "Figure N."; the box is its plot's frame with
/// room for the tick labels, and the frame), else PAGE and `box=`.
fn locate(ds: &Datasheet, args: &[String]) -> Result<(usize, Option<Rect>, Option<Rect>), String> {
    let Some((f, given)) = the_figure(ds, args)? else {
        let p = args.get(2).and_then(|p| p.parse::<usize>().ok()).filter(|p| *p >= 1).ok_or("PAGE (from 1), or fig=N")?;
        return Ok((p - 1, rect(arg(args, "box")), None));
    };
    let n = arg(args, "fig").or(arg(args, "plot")).unwrap_or_default();
    let img = ds.render(f.page, 4.0)?;
    let k = img.width as f32 / ds.page_size(f.page).map_or(1.0, |s| s.0);
    let a = f.area;
    let frame = given.or_else(|| plot_frame(&img, k, a));
    // the frame and its labels: the vertical axis's left of it, the horizontal axis's below
    let b = frame.map_or(a, |r| Rect { x0: (r.x0 - 50.0).max(a.x0), y0: (r.y0 - 8.0).max(a.y0), x1: (r.x1 + 14.0).min(a.x1), y1: (r.y1 + 30.0).min(a.y1) });
    eprintln!("# fig {n}: p.{} box={:.1},{:.1},{:.1},{:.1}{}", f.page + 1, b.x0, b.y0, b.x1, b.y1, frame.map_or(String::new(), |r| format!(" frame={:.1},{:.1},{:.1},{:.1}", r.x0, r.y0, r.x1, r.y1)));
    Ok((f.page, Some(b), frame))
}

fn arg<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.iter().find_map(|a| a.strip_prefix(&format!("{key}=")))
}

fn rect(s: Option<&str>) -> Option<Rect> {
    let v: Vec<f32> = s?.split(',').filter_map(|t| t.trim().parse().ok()).collect();
    let [x0, y0, x1, y1] = v.as_slice() else { return None };
    Some(Rect { x0: *x0, y0: *y0, x1: *x1, y1: *y1 })
}

fn inside(r: &Option<Rect>, x: f32, y: f32) -> bool {
    r.as_ref().is_none_or(|r| r.x0 <= x && x <= r.x1 && r.y0 <= y && y <= r.y1)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(cmd), Some(file)) = (args.first(), args.get(1)) else {
        return Err("ds text|table|labels|render|trace FILE.pdf ... (crates/datasheet/examples/ds.rs)".into());
    };
    if cmd == "svg" {
        return svg(&args, file);
    }
    let ds = Datasheet::open_file(std::path::Path::new(file))?;
    // `ocr=1`: pages without text (a scanned PDF) are read by the OCR of Windows
    ds.set_ocr(args.iter().any(|a| a == "ocr=1"));
    let page = || -> Result<usize, String> { args.get(2).and_then(|p| p.parse::<usize>().ok()).filter(|p| *p >= 1).map(|p| p - 1).ok_or_else(|| "PAGE (from 1)".to_string()) };
    match cmd.as_str() {
        "text" => {
            let p = page()?;
            // `table`: with the words drawn by glyphs without Unicode, recovered by the OCR (`Datasheet::table_words`)
            let mut w = if args.iter().any(|a| a == "table") { ds.table_words(p) } else { ds.words(p).to_vec() };
            w.sort_by(|a, b| ((a.rect.y0 + a.rect.y1) / 2.0).total_cmp(&((b.rect.y0 + b.rect.y1) / 2.0)).then(a.rect.x0.total_cmp(&b.rect.x0)));
            // a line: the words within 2.5 points of its first one's height, from left to right (cells set a point higher or lower than
            // the rest of their row stay in their place)
            let middle = |x: &datasheet::Word| (x.rect.y0 + x.rect.y1) / 2.0;
            let mut lines: Vec<Vec<&datasheet::Word>> = vec![];
            for x in &w {
                match lines.last_mut() {
                    Some(l) if (middle(x) - middle(l[0])).abs() <= 2.5 => l.push(x),
                    _ => lines.push(vec![x]),
                }
            }
            for l in &mut lines {
                let y = middle(l[0]);
                l.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
                println!("{y:6.1}:{}", l.iter().map(|x| format!(" [{:.0}]{}", x.rect.x0, x.text)).collect::<String>());
            }
        }
        "absmax" => {
            for r in ds.absolute_maximum_of(ds.name_candidates().first().map(String::as_str)) {
                println!("p.{} {} {} {}", r.page + 1, r.symbol, r.value, r.unit);
            }
        }
        "figures" => {
            for f in ds.figures() {
                let side = if f.area.y0 < f.rect.y0 { "graph above" } else { "graph below" };
                println!("p.{} {:?} {} ({side})", f.page + 1, f.curves, f.caption);
            }
        }
        "pins" => {
            // ds pins FILE: the pin table and the pin drawing the draft would take
            let tables = ds.find_pin_tables();
            if tables.is_empty() {
                println!("table: none");
            }
            for f in tables {
                println!("table p.{}{}: {}  io: {:?}", f.page + 1, f.package.map_or(String::new(), |p| format!(" [{p}]")), datasheet::pin_lines(&f.pins).replace('\n', ", "), f.io);
            }
            if let Some(f) = ds.find_pin_list() {
                println!("list p.{}{}: {}", f.page + 1, f.package.map_or(String::new(), |p| format!(" [{p}]")), datasheet::pin_lines(&f.pins).replace('\n', ", "));
            }
            match ds.find_pin_drawing() {
                Some(f) => println!("drawing p.{}: {}", f.page + 1, datasheet::pin_lines(&f.pins).replace('\n', ", ")),
                None => println!("drawing: none"),
            }
        }
        "leads" => {
            // ds leads FILE [FAMILY]: a three-lead part's pins as `lead_pins` finds them (a text, a drawing, the OCR)
            match ds.lead_pins(args.get(2).map(|s| s.as_str())) {
                Some(p) => println!("p.{} {:?}: {:?}", p.page + 1, p.from, p.pins),
                None => println!("none"),
            }
        }
        "lands" => {
            // ds lands FILE: the recommended land patterns read (`land::land_patterns`) and the pages with such a heading
            let q = datasheet::Heading::LandPattern.queries();
            let pages: Vec<usize> = (0..ds.page_count()).filter(|&p| ds.search_page_any(p, &q).iter().any(|h| !h.in_contents)).map(|p| p + 1).collect();
            println!("heading pages {pages:?}");
            for l in ds.land_patterns() {
                println!("p.{} {:?} pins {} pad {:.2}x{:.2} pitch {:?} row {:?} quad {} ep {:?}{}{}", l.page + 1, l.family, l.pins, l.pad_l, l.pad_w, l.pitch, l.row, l.quad, l.ep, l.sides.map_or(String::new(), |v| format!(" sides {v:?}")), l.tab.map_or(String::new(), |t| format!(" {t:?}")));
            }
        }
        "rt" => {
            // ds rt FILE: the resistance-temperature columns of an NTC's tables (`rt_table`), with B25/85
            for c in ds.rt_columns() {
                println!("p.{} {} {} points R25 {:?} B25/85 {:.1?} from {:?} to {:?}", c.page + 1, c.part.as_deref().unwrap_or("-"), c.points.len(), c.r25(), c.b(25.0, 85.0), c.points[0], c.points[c.points.len() - 1]);
            }
        }
        "dims" => {
            // ds dims FILE: the package dimension tables, each with the package its page is titled with
            for t in ds.dimension_tables() {
                println!("p.{} {:?}{} {}", t.page + 1, t.package, if t.from_inch { " inch" } else { "" }, t.rows.iter().map(|(k, v)| format!("{k} {:.2}", v.typical().unwrap_or(0.0))).collect::<Vec<_>>().join(" "));
            }
        }
        "caselands" => {
            // ds caselands FILE: a surface-mount electrolytic capacitor's lands by case (`case_land`)
            for c in ds.case_lands() {
                println!("p.{} {} ø{} L {:?}: a {} b {} c {} base {:?}", c.page + 1, c.code, c.d, c.l, c.a, c.b, c.c, c.base);
            }
        }
        "conds" => {
            // ds conds FILE: the table's conditions each kind of graph's curve is picked by (`curve_conditions`)
            use datasheet::figures::Curve;
            for c in [Curve::Ripple, Curve::NoiseDensity, Curve::Dropout] {
                println!("{c:?}: {:?}", ds.curve_conditions(c));
            }
        }
        "fet" => {
            // ds fet FILE [FAMILY]: a MOSFET's pins from a sentence or a front view's letters (`lead_pins`)
            match ds.lead_pins(args.get(2).map(String::as_str)) {
                Some(p) => println!("p.{} {:?}: {}", p.page + 1, p.from, datasheet::pin_lines(&p.pins).replace('\n', ", ")),
                None => println!("none"),
            }
        }
        "parts" => {
            // the part numbers of a family (`ds parts FILE NAME`) and the voltage options
            let name = args.get(2).ok_or("parts FILE NAME")?;
            let (pkgs, temps) = (ds.part_packages(name), ds.part_temperatures(name));
            for (p, page) in ds.part_numbers(name) {
                let pkg = pkgs.iter().find(|x| x.0 == p).map_or("", |x| x.1.as_str());
                let t = temps.iter().find(|x| x.0 == p).map_or(String::new(), |x| format!("{}..{} C", x.1.0, x.1.1));
                println!("p.{} {p} {pkg} {t} {}", page + 1, ds.grade_of(&p).unwrap_or_default());
            }
            println!("options {:?}", ds.voltage_options());
        }
        "caps" => {
            // ds caps FILE: the capacitors named with a value
            if let Some(e) = ds.esr() {
                println!("ESR {:?}..{:?} ohm p.{} input too {}", e.lo, e.hi, e.page + 1, e.input_too);
            }
            for c in ds.capacitors() {
                println!("{} {}{:.3e} F  x{}  p.{}", c.name, if c.at_least { ">= " } else { "" }, c.farads, c.count, c.page + 1);
            }
        }
        "lineup" => {
            // ds lineup FILE: the lineup tables (headers and the first rows) and the electrolytic capacitors read off them
            let pages: Vec<&[datasheet::Word]> = (0..ds.page_count()).map(|p| ds.words(p)).collect();
            let tables = datasheet::lineup::lineups(&pages);
            for t in &tables {
                println!("p.{} {} rows, headers {:?}", t.page + 1, t.rows.len(), t.headers);
                for r in t.rows.iter().take(3) {
                    println!("    {} [{}] {:?}", r.part, r.group, r.cells);
                }
            }
            for r in datasheet::lineup::electrolytic(&tables).iter().take(12) {
                println!("{} {}µF {:?}V {}x{} tanδ {:?} Z {:?} ripple {:?} A", r.part, r.cap_uf, r.volts, r.d_mm, r.l_mm, r.tan_d, r.impedance, r.ripple_a);
            }
            for r in datasheet::lineup::zener(&tables).iter().take(40) {
                println!("{} VZ {} IZT {:?} ZZT {:?}{} ZZK {:?} IZK {:?} IR {:?} VR {:?} IZM {:?}", r.part, r.vz, r.izt, r.zzt, if r.zzt_typ { " typ" } else { "" }, r.zzk, r.izk, r.ir, r.vr, r.izm);
            }
        }
        "rev" => {
            // ds rev FILE: the revision and date, and the table values a part keeps
            let r = ds.revision();
            println!("rev {:?} date {:?}", r.rev, r.date);
            for v in ds.key_values() {
                println!("  p.{} {} [{}] {}", v.page, v.symbol, v.conditions, v.shown());
            }
        }
        "chip" => {
            // ds chip FILE: the chip dimension tables (size, L, W, the terminal underneath)
            for c in ds.chip_sizes() {
                println!("p.{} {} ({:?}) L {:?} W {:?} terminal {:?} from {}", c.page + 1, c.code, c.inch_code(), c.len, c.width, c.term, c.term_from);
            }
        }
        "thermal" => {
            // ds thermal FILE: the thermal resistances (table rows and deratings), then the derating curves drawn
            for r in ds.thermal().into_iter().chain(ds.derating_curves()) {
                println!("p.{} {:?} {:.3} K/W cols={}{}{}  | {}", r.page + 1, r.to, r.k_per_w, r.columns, if r.from_derating { " (derating)" } else { "" }, r.derate_from.map_or(String::new(), |t| format!(" from {t} °C")), r.text);
                if !r.cells.is_empty() {
                    println!("    {}", r.cells.iter().map(|(h, v)| format!("{h}: {}", v.map_or("-".into(), |v| v.to_string()))).collect::<Vec<_>>().join(", "));
                }
            }
        }
        "cond" => {
            // ds cond FILE NAME: the values of NAME=… printed in each graph ("VCE")
            let name = args.get(2).map(String::as_str).unwrap_or("VCE");
            for f in ds.figures().iter().filter(|f| !f.curves.is_empty()) {
                println!("p.{} {:?} {}: {:?}", f.page + 1, f.curves, f.caption, ds.figure_condition(f, name));
            }
        }
        "axes" => {
            for f in ds.figures().iter().filter(|f| !f.curves.is_empty()) {
                let show = |a: &datasheet::axes::ReadAxis| format!("{}{} ×{} [{}]", if a.log { "log " } else { "" }, a.ticks.len(), a.prefix, a.ticks.iter().map(|t| t.1.as_str()).collect::<Vec<_>>().join(" "));
                match ds.figure_axes(f) {
                    Some(a) => {
                        println!("p.{} {:?} {}\n    x: {}\n    y: {}", f.page + 1, f.curves, f.caption, show(&a.x), show(&a.y));
                        // where the part form puts them: on the grid's lines
                        let (on, moved) = ds.axes_on_grid(f, a.clone());
                        if on != a {
                            println!("    on the grid: moved {moved:.1} pt; x {} y {}", show(&on.x), show(&on.y));
                        }
                    }
                    None => println!("p.{} {:?} {}
    (no axes)", f.page + 1, f.curves, f.caption),
                }
            }
        }
        "pick" => {
            for f in ds.figures().iter().filter(|f| !f.curves.is_empty()) {
                let Some(a) = ds.figure_axes(f) else { continue };
                let img = ds.render(f.page, 4.0)?;
                let k = img.width as f32 / ds.page_size(f.page).map_or(1.0, |s| s.0);
                let names: Vec<(&str, &[&str])> = if f.curves.contains(&datasheet::figures::Curve::Capacitance) { vec![("Cob", &["cob", "cobo"]), ("Cib", &["cib", "cibo"]), ("", &[])] } else { vec![("", &[])] };
                for (&c, (tag, names)) in f.curves.iter().flat_map(|c| names.iter().map(move |n| (c, n))) {
                    let want = ds.curve_conditions(c);
                    let words = datasheet::pick::words_with_drawn_labels(&ds, f.page, &a);
                    let picked = datasheet::pick::pick_with(&img, k, &words, &a, c, names, &want);
                    // `save=DIR`: the page with the curve taken drawn in red, one picture a curve
                    if let (Some(dir), datasheet::pick::Pick::One { path, .. }) = (arg(&args, "save"), &picked) {
                        let mut pic = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.rgba.clone()).ok_or("picture")?;
                        for &(x, y) in path {
                            for d in -2i32..=2 {
                                let (px, py) = ((x * k) as i32, (y * k) as i32 + d);
                                if px >= 0 && py >= 0 && (px as u32) < pic.width() && (py as u32) < pic.height() {
                                    pic.put_pixel(px as u32, py as u32, image::Rgba([255, 0, 0, 255]));
                                }
                            }
                        }
                        let out = format!("{dir}/pick_p{}_{c:?}{tag}.png", f.page + 1);
                        pic.save(&out).map_err(|e| e.to_string())?;
                    }
                    // `pts=N`: N points of the curve taken, in the graph's units (the axis's prefix applied: "mA" → A)
                    let values = match (&picked, arg(&args, "pts").and_then(|n| n.parse::<usize>().ok())) {
                        (datasheet::pick::Pick::One { path, .. }, Some(n)) if n >= 2 => {
                            let axis = |r: &datasheet::axes::ReadAxis| datasheet::graph::Axis { log: r.log, ticks: r.ticks.iter().filter_map(|(at, t)| datasheet::graph::tick_value(t).map(|v| datasheet::graph::Tick { at: *at, value: v })).collect() };
                            let (ax, ay) = (axis(&a.x), axis(&a.y));
                            let step = (path.len() - 1) as f32 / (n - 1) as f32;
                            (0..n)
                                .filter_map(|i| path.get((i as f32 * step).round() as usize))
                                .filter_map(|&(x, y)| Some((ax.value(x)? * a.x.prefix, ay.value(y)? * a.y.prefix)))
                                .map(|(x, y)| format!("[{x:.4e}, {y:.4e}]"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        }
                        _ => String::new(),
                    };
                    let what = match picked {
                        datasheet::pick::Pick::One { path, by } => format!("one by {by:?}: x {:.0}..{:.0} y {:.0}..{:.0}{}", path[0].0, path[path.len() - 1].0, path[0].1, path[path.len() - 1].1, if values.is_empty() { String::new() } else { format!("
    {values}") }),
                        datasheet::pick::Pick::Several(c) => format!("{} curves, no label", c.len()),
                        datasheet::pick::Pick::None => "no curve".into(),
                    };
                    println!("p.{} {} {c:?}{tag}: {what}", f.page + 1, f.caption);
                }
            }
        }
        "ocr" => {
            // the words the OCR reads off a page, in page points: `box=x0,y0,x1,y1` a part of it, `px=4` pixels per
            // point, `bin=160` black and white at that grey, `thick=1` strokes made thicker by that many pixels
            let p = page()?;
            let (w, h) = ds.page_size(p).ok_or("page size")?;
            let b = rect(arg(&args, "box")).unwrap_or(Rect { x0: 0.0, y0: 0.0, x1: w, y1: h });
            let px: f32 = arg(&args, "px").and_then(|s| s.parse().ok()).unwrap_or(2400.0 / (b.x1 - b.x0).max(b.y1 - b.y0));
            let page_img = ds.render(p, px)?;
            let k = page_img.width as f32 / w;
            let (cx, cy) = ((b.x0 * k) as usize, (b.y0 * k) as usize);
            let (cw, ch) = ((((b.x1 - b.x0) * k) as usize).min(page_img.width - cx), (((b.y1 - b.y0) * k) as usize).min(page_img.height - cy));
            let mut rgba = Vec::with_capacity(cw * ch * 4);
            for y in cy..cy + ch {
                rgba.extend_from_slice(&page_img.rgba[(y * page_img.width + cx) * 4..(y * page_img.width + cx + cw) * 4]);
            }
            let mut img = datasheet::PageImage { width: cw, height: ch, rgba };
            if let Some(t) = arg(&args, "bin").and_then(|s| s.parse::<u32>().ok()) {
                for q in img.rgba.as_chunks_mut::<4>().0 {
                    let l = (299 * q[0] as u32 + 587 * q[1] as u32 + 114 * q[2] as u32) / 1000;
                    let v = if l < t { 0 } else { 255 };
                    q[..3].copy_from_slice(&[v, v, v]);
                }
            }
            if let Some(n) = arg(&args, "thick").and_then(|s| s.parse::<usize>().ok()) {
                for _ in 0..n {
                    let src = img.rgba.clone();
                    let dark = |x: usize, y: usize| src[(y * cw + x) * 4] < 128;
                    for y in 1..ch - 1 {
                        for x in 1..cw - 1 {
                            if dark(x - 1, y) || dark(x + 1, y) || dark(x, y - 1) || dark(x, y + 1) {
                                img.rgba[(y * cw + x) * 4..(y * cw + x) * 4 + 3].copy_from_slice(&[0, 0, 0]);
                            }
                        }
                    }
                }
            }
            if let Some(out) = arg(&args, "save") {
                image::RgbaImage::from_raw(cw as u32, ch as u32, img.rgba.clone()).ok_or("image")?.save(out).map_err(|e| e.to_string())?;
            }
            for o in datasheet::ocr::read(&img).ok_or("no OCR (Windows only, or the picture is too big)")? {
                println!("{:6.1} {:6.1}  {}", b.x0 + o.x0 / k, b.y0 + (o.y0 + o.y1) / 2.0 / k, o.text);
            }
        }
        "ocrpng" => {
            // ds ocrpng X FILE.png: the words the OCR reads off a picture file (to try how a picture should be cut)
            let img = image::open(&args[2]).map_err(|e| e.to_string())?.to_rgba8();
            let img = datasheet::PageImage { width: img.width() as usize, height: img.height() as usize, rgba: img.into_raw() };
            for o in datasheet::ocr::read(&img).ok_or("no OCR")? {
                println!("{:7.1} {:7.1}  {}", o.x0, (o.y0 + o.y1) / 2.0, o.text);
            }
        }
        "inductors" => {
            // ds inductors FILE: the power inductors of the lineup tables (`Datasheet::inductor_rows`)
            for r in ds.inductor_rows() {
                println!("{r:?}");
            }
        }
        "words" => {
            // every word of a page with its box and the code points of its text (to see odd characters)
            let p = page()?;
            let b = rect(arg(&args, "box"));
            for w in ds.words(p).iter().filter(|w| inside(&b, w.rect.x0, w.rect.y0)) {
                println!("{:7.2} {:7.2} {:7.2} {:7.2}  {:?} {:?}", w.rect.x0, w.rect.y0, w.rect.x1, w.rect.y1, w.text, w.text.chars().map(|c| c as u32).collect::<Vec<_>>());
            }
        }
        "kind" => {
            println!("{:?} {:?} p_type={:?}", ds.category_hint(), ds.name_candidates(), ds.p_type());
        }
        "table" => {
            // ds table FILE SYM... [part=MC7805CTG]: the rows of a grade's columns (`Datasheet::spec_values_for`)
            let part = arg(&args, "part");
            for sym in args[2..].iter().filter(|a| !a.starts_with("part=")) {
                let rows = match &part {
                    Some(p) => ds.spec_values_for(sym, p),
                    None => ds.spec_values(sym),
                };
                for v in rows {
                    let f = |x: Option<f64>| x.map_or("-".to_string(), |x| format!("{x}"));
                    println!("p.{} {} | {} | min {} typ {} max {} {}", v.page + 1, v.symbol, v.conditions, f(v.min), f(v.typ), f(v.max), v.unit.as_deref().unwrap_or("?"));
                }
            }
        }
        "labels" => {
            let p = page()?;
            let b = rect(arg(&args, "box"));
            for (t, x, y) in number_labels(ds.words(p)).into_iter().filter(|l| inside(&b, l.1, l.2)) {
                println!("{t}\t{x:.1}\t{y:.1}");
            }
        }
        "holes" => {
            let p = page()?;
            let b = rect(arg(&args, "box")).ok_or("holes FILE PAGE box=x0,y0,x1,y1 [pitch=MM]")?;
            let l = match arg(&args, "pitch").and_then(|v| v.parse::<f64>().ok()) {
                Some(mm) => ds.hole_layout_pitch(p, b, mm)?,
                None => ds.hole_layout(p, b, None)?,
            };
            if args.iter().any(|a| a == "words") {
                for w in ds.drawn_words_at(p, b, 8.0) {
                    println!("word {:?} at ({:.1}, {:.1})-({:.1}, {:.1})", w.text, w.rect.x0, w.rect.y0, w.rect.x1, w.rect.y1);
                }
            }
            println!("{:.4} mm a point (from {})", l.mm_per_pt, if l.scaled_by.is_empty() { "pitch=".to_string() } else { l.scaled_by.join(" ") });
            if !l.unmatched.is_empty() {
                println!("lengths that fit no distance between holes: {}", l.unmatched.join(" "));
            }
            for h in &l.holes {
                println!("{}\t{:.2}\t{:.2}\tφ{:.2}{}{}\t(at {:.1}, {:.1})", h.pin.as_deref().unwrap_or("?"), h.x, h.y, h.d, if h.d_printed { "" } else { " (drawn)" }, if h.filled { " filled" } else { "" }, h.at.0, h.at.1);
            }
        }
        "render" => {
            let p = page()?;
            let out = args.get(3).ok_or("render FILE PAGE OUT.png")?;
            let scale: f32 = arg(&args, "scale").and_then(|s| s.parse().ok()).unwrap_or(2.0);
            let img = ds.render(p, scale)?;
            let k = img.width as f32 / ds.page_size(p).map_or(1.0, |s| s.0);
            let full = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.rgba).ok_or("picture")?;
            let pic = match rect(arg(&args, "box")) {
                Some(r) => image::imageops::crop_imm(&full, (r.x0 * k) as u32, (r.y0 * k) as u32, ((r.x1 - r.x0) * k) as u32, ((r.y1 - r.y0) * k) as u32).to_image(),
                None => full,
            };
            pic.save(out).map_err(|e| e.to_string())?;
            println!("{out} ({} x {} px, {k:.2} px per point)", pic.width(), pic.height());
        }
        "trace" => {
            let (p, b, frame) = locate(&ds, &args)?;
            let Some(bx) = b else { return Err("trace needs box=x0,y0,x1,y1 (the graph with its tick labels) or fig=N".into()) };
            let labels: Vec<_> = number_labels(ds.words(p)).into_iter().filter(|l| inside(&b, l.1, l.2)).collect();
            let scale: f32 = arg(&args, "scale").and_then(|s| s.parse().ok()).unwrap_or(4.0);
            let img = ds.render(p, scale)?;
            let k = img.width as f32 / ds.page_size(p).map_or(1.0, |s| s.0);
            // the plot's frame: from fig=, else found in the box when xgrid= / ygrid= / legend need it (a box given by hand
            // is read as before)
            let wants_frame = ["xgrid", "ygrid"].iter().any(|key| arg(&args, key).is_some()) || args.iter().any(|a| a == "legend");
            let frame = frame.or_else(|| if wants_frame { plot_frame(&img, k, bx) } else { None }).unwrap_or(bx);
            let pick = |list: Option<&str>, horizontal: bool| -> Result<Axis, String> {
                let mut ticks = vec![];
                let log = args.iter().any(|a| a == if horizontal { "xlog" } else { "ylog" });
                // xgrid= / ygrid=: the values printed at the grid's lines (labels that are pictures), `datasheet::plot_read::grid_ticks`
                if let Some(spec) = arg(&args, if horizontal { "xgrid" } else { "ygrid" }) {
                    let lines = frame_lines(&img, k, frame, horizontal);
                    let t = if spec == "auto" {
                        // the numbers printed under the plot (left of it), each moved onto its grid line
                        let near = |l: &&(String, f32, f32)| if horizontal { l.1 > frame.x0 - 8.0 && l.1 < frame.x1 + 8.0 && l.2 > frame.y1 + 4.0 && l.2 < frame.y1 + 22.0 } else { l.2 > frame.y0 - 8.0 && l.2 < frame.y1 + 4.0 && l.1 < frame.x0 + 2.0 && l.1 > frame.x0 - 32.0 };
                        let mut found: Vec<(f64, f32)> = number_labels(ds.words(p)).iter().filter(near).filter_map(|l| datasheet::graph::tick_value(&l.0).map(|v| (v, if horizontal { l.1 } else { l.2 }))).collect();
                        if args.iter().any(|a| a == "abs") {
                            found.iter_mut().for_each(|t| t.0 = t.0.abs());
                        }
                        snap_ticks(&found, &lines, log)
                    } else {
                        grid_ticks(&lines, spec, log, horizontal)
                    }
                    .map_err(|e| format!("{} axis: {e}", if horizontal { "x" } else { "y" }))?;
                    eprintln!("# {}: {}", if horizontal { "xgrid" } else { "ygrid" }, t.iter().map(|t| format!("{}@{:.1}", t.value, t.at)).collect::<Vec<_>>().join(","));
                    ticks.extend(t);
                }
                // ticks given by hand: xt= / yt= VALUE@POSITION (page points), for labels that are pictures (`ds grid`)
                for t in arg(&args, if horizontal { "xt" } else { "yt" }).unwrap_or("").split(',').filter(|s| !s.is_empty()) {
                    let (v, at) = t.split_once('@').ok_or_else(|| format!("{t}: write VALUE@POSITION"))?;
                    let value = datasheet::graph::tick_value(v).ok_or_else(|| format!("{v}: not a number"))?;
                    let value = if args.iter().any(|a| a == "abs") { value.abs() } else { value };
                    ticks.push(Tick { at: at.parse().map_err(|_| format!("{at}: not a position"))?, value });
                }
                for t in list.unwrap_or("").split(',').filter(|s| !s.is_empty()) {
                    let same = labels.iter().filter(|l| l.0 == t);
                    let l = if horizontal { same.max_by(|a, b| a.2.total_cmp(&b.2)) } else { same.min_by(|a, b| a.1.total_cmp(&b.1)) };
                    let l = l.ok_or_else(|| format!("no label '{t}' in the box"))?;
                    // `abs`: a PNP's graph labels its axes with negative numbers; its readings are written as magnitudes
                    let value = datasheet::graph::tick_value(t).ok_or("label")?;
                    let value = if args.iter().any(|a| a == "abs") { value.abs() } else { value };
                    ticks.push(Tick { at: if horizontal { l.1 } else { l.2 }, value });
                }
                let a = Axis { log, ticks };
                match a.problem() {
                    Some(e) => Err(format!("{} axis: {e}", if horizontal { "x" } else { "y" })),
                    None => Ok(a),
                }
            };
            let g = Graph { page: p, x: pick(arg(&args, "x"), true)?, y: pick(arg(&args, "y"), false)?, points: vec![] };
            // the plot: its frame when one was found (fig=, xgrid= ...; the tick labels below it are pictures), else the box
            // (its frame lines are straight and left out, its labels are words and left out)
            let (top, bottom) = if frame != bx { (frame.y0, frame.y1) } else { (bx.y0, bx.y1) };
            // a tick off the line of the others, or off the grid's lines: a label taken for the wrong tick
            let plot = Rect {
                x0: g.x.ticks.iter().map(|t| t.at).fold(f32::MAX, f32::min),
                x1: g.x.ticks.iter().map(|t| t.at).fold(f32::MIN, f32::max),
                y0: g.y.ticks.iter().map(|t| t.at).fold(f32::MAX, f32::min),
                y1: g.y.ticks.iter().map(|t| t.at).fold(f32::MIN, f32::max),
            };
            for (name, axis, vertical) in [("x", &g.x, true), ("y", &g.y, false)] {
                for v in axis.misplaced() {
                    eprintln!("warning: {name} tick {v} is off the line the other ticks make");
                }
                if arg(&args, if vertical { "xgrid" } else { "ygrid" }).is_some() {
                    continue;
                }
                for (v, d) in axis.off_grid(&datasheet::graph::grid_lines(&img, k, plot, vertical)) {
                    eprintln!("warning: {name} tick {v} is {d:.1} pt from the nearest grid line");
                }
            }
            // the colour to keep to: colour=RRGGBB, or `pale` (the colour of the line at the seed, however light)
            let colour = match arg(&args, "colour") {
                Some(h) if h.len() == 6 => {
                    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| format!("colour={h}: RRGGBB in hex"));
                    Some(datasheet::graph::Colour::Near([c(0)?, c(2)?, c(4)?]))
                }
                Some(h) => return Err(format!("colour={h}: RRGGBB in hex")),
                None => None,
            };
            let pale = args.iter().any(|a| a == "pale");
            // shiftx=AT:TO / shifty=AT:TO (with `times`): the curve moved onto a table's value
            let shift = [("shiftx", true), ("shifty", false)].into_iter().find_map(|(key, across)| {
                let (at, to) = arg(&args, key)?.split_once(':')?;
                Some(datasheet::graph::Shift { across, at: datasheet::graph::tick_value(at)?, to: datasheet::graph::tick_value(to)?, times: args.iter().any(|a| a == "times") })
            });
            let n: usize = arg(&args, "n").and_then(|s| s.parse().ok()).unwrap_or(12);
            let print_path = |path: &[(f32, f32)]| -> Result<(), String> {
                println!("# traced {} steps, page x {:.1} .. {:.1}", path.len(), path[0].0, path[path.len() - 1].0);
                let vals: Vec<(f64, f64)> = datasheet::graph::spread_along(path, n).into_iter().filter_map(|(x, y)| g.value_at(x, y)).collect();
                let vals = match shift {
                    Some(s) => {
                        println!("# moved: {s:?}");
                        datasheet::graph::shifted(&vals, s)?
                    }
                    None => vals,
                };
                for (a, b) in vals {
                    println!("{a:.5}	{b:.5}");
                }
                Ok(())
            };
            // `legend`: the curves named by the legend's entries (a short line of the curve's colour, its name to the right;
            // names drawn as pictures read by the OCR), and with at= each one's values there, a column a name
            if args.iter().any(|a| a == "legend") {
                let mut words = ds.words(p).to_vec();
                // the OCR at two sizes (each misses some small names): a word of the second only where the first has none
                for w in ds.drawn_words_at(p, frame, 4.0).into_iter().chain(ds.drawn_words_at(p, frame, 8.0)) {
                    let (cx, cy) = ((w.rect.x0 + w.rect.x1) / 2.0, (w.rect.y0 + w.rect.y1) / 2.0);
                    if !words.iter().any(|o| o.rect.x0 <= cx && cx <= o.rect.x1 && o.rect.y0 <= cy && cy <= o.rect.y1) {
                        words.push(w);
                    }
                }
                let entries = legend(&img, k, &words, frame);
                if entries.is_empty() {
                    return Err("no legend found in the plot (a short coloured line with its name to the right)".into());
                }
                for e in &entries {
                    println!("# {:02x}{:02x}{:02x}  {}", e.colour[0], e.colour[1], e.colour[2], e.name);
                }
                let mut skip: Vec<Rect> = words.iter().map(|w| w.rect).collect();
                skip.extend(entries.iter().map(|e| Rect { x0: e.rect.x0 - 1.0, y0: e.rect.y0 - 1.0, x1: e.rect.x1 + 1.0, y1: e.rect.y1 + 1.0 }));
                let ats: Vec<f64> = arg(&args, "at").unwrap_or("").split(',').filter_map(datasheet::graph::tick_value).collect();
                if !ats.is_empty() {
                    println!("at\t{}", entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join("\t"));
                }
                for v in ats {
                    let x = g.x.position(v).ok_or("at= off the axis")?;
                    let cols: Vec<String> = legend_crossings(&img, k, x, frame.y0 - 1.0, frame.y1 + 1.0, &skip, &entries)
                        .into_iter()
                        .map(|ys| {
                            let vals: Vec<String> = ys.into_iter().filter_map(|y| g.y.value(y)).map(|y| format!("{y:.5}")).collect();
                            if vals.is_empty() { "-".to_string() } else { vals.join("/") }
                        })
                        .collect();
                    println!("{v}\t{}", cols.join("\t"));
                }
                return Ok(());
            }
            // label=TEXT: the curve that label names (in the plot, or a note's marker), `pale` for light curves
            if let Some(l) = arg(&args, "label") {
                // with the words the figure draws (read by the OCR: BT136's "(1)" … "(3)" are lines, not text)
                let mut words = ds.words(p).to_vec();
                words.extend(ds.drawn_words_at(p, bx, 4.0));
                let (path, by) = datasheet::pick::by_label(&img, k, &words, plot, l, pale)?;
                println!("# by \"{by}\"");
                return print_path(&path);
            }
            // `rows`: at= is a value of the vertical axis, and the answer the horizontal values (a forward voltage at a current)
            let rows = args.iter().any(|a| a == "rows");
            // `strokes`: the curves the page draws inside the box as vectors (stroked lines and filled outlines, exact, no
            // picture: `Datasheet::vector_curves`): each curve's points in the axes' values; with at= (and `rows`) where
            // each curve crosses those values
            if args.iter().any(|a| a == "strokes") {
                let ats: Vec<f64> = arg(&args, "at").unwrap_or("").split(',').filter_map(datasheet::graph::tick_value).collect();
                // the grid, the frame, arrows and label boxes are left out (`curve_lines`); `all` prints them too
                let lines = datasheet::graph::joined(&ds.vector_curves(p, bx));
                let curves = if args.iter().any(|a| a == "all") {
                    lines.clone()
                } else {
                    // (`curve_lines` cuts a curve a point inside the frame: the whole line is read)
                    let f = if frame == bx { plot } else { frame };
                    lines.iter().filter(|l| !datasheet::graph::curve_lines(std::slice::from_ref(*l), f).is_empty()).cloned().collect()
                };
                if curves.len() < lines.len() {
                    println!("# {} curves ({} other lines left out: the grid, arrows, boxes; `all` prints them)", curves.len(), lines.len() - curves.len());
                }
                for (n, c) in curves.iter().enumerate() {
                    let vals: Vec<(f64, f64)> = c.points.iter().filter_map(|q| g.value_at(q.0, q.1)).collect();
                    let (first, last) = (vals.first().copied().unwrap_or_default(), vals.last().copied().unwrap_or_default());
                    println!("# curve {n}: {} points, {} {}, from {:.4}:{:.4} to {:.4}:{:.4}", vals.len(), if c.dashed { "dashed" } else { "solid" }, if c.filled { "outline" } else { "line" }, first.0, first.1, last.0, last.1);
                    if ats.is_empty() {
                        continue;
                    }
                    let out: Vec<String> = ats
                        .iter()
                        .map(|&v| {
                            let hit = if rows {
                                g.y.position(v).and_then(|y| c.x_at(y)).and_then(|x| g.x.value(x))
                            } else {
                                g.x.position(v).and_then(|x| c.y_at(x)).and_then(|y| g.y.value(y))
                            };
                            format!("{v}:{}", hit.map_or("-".to_string(), |h| format!("{h:.4}")))
                        })
                        .collect();
                    println!("{}", out.join(" "));
                }
                return Ok(());
            }
            // `through=X:Y,X:Y,...`: a smooth curve through these points (values of the axes: the two ends and any
            // between, roughly), laid on the ink near them (`graph::fit_curve`)
            if let Some(f) = arg(&args, "through") {
                let mut knots = vec![];
                for pt in f.split(',') {
                    let (fx, fy) = pt.split_once(':').ok_or("through=X:Y,X:Y,... (values of the axes)")?;
                    let (fx, fy) = (datasheet::graph::tick_value(fx).ok_or("through: X")?, datasheet::graph::tick_value(fy).ok_or("through: Y")?);
                    knots.push((g.x.position(fx).ok_or("through: X off the axis")?, g.y.position(fy).ok_or("through: Y off the axis")?));
                }
                let c = match (colour, pale) {
                    (Some(c), _) => c,
                    (None, true) => datasheet::graph::Colour::Near(datasheet::graph::colour_near(&img, k, knots[0]).ok_or("no line near through=")?),
                    (None, false) => datasheet::graph::Colour::Any,
                };
                let path = datasheet::graph::fit_curve(&img, k, &knots, c, 4.0);
                if let Some(out) = arg(&args, "overlay") {
                    overlay(&img, k, bx, &[(&path, [230, 0, 0]), (&knots, [0, 120, 255])], out)?;
                }
                return print_path(&path);
            }
            if let Some(f) = arg(&args, "follow") {
                let (fx, fy) = f.split_once(':').ok_or("follow=X:Y (values of the axes)")?;
                let (fx, fy) = (datasheet::graph::tick_value(fx).ok_or("follow: X")?, datasheet::graph::tick_value(fy).ok_or("follow: Y")?);
                let seed = (g.x.position(fx).ok_or("follow: X off the axis")?, g.y.position(fy).ok_or("follow: Y off the axis")?);
                let skip: Vec<Rect> = ds.words(p).iter().map(|w| w.rect).collect();
                let c = match (colour, pale) {
                    (Some(c), _) => c,
                    (None, true) => datasheet::graph::Colour::Near(datasheet::graph::colour_near(&img, k, seed).ok_or("no line near follow=")?),
                    (None, false) => datasheet::graph::Colour::Any,
                };
                // `to=X:Y`: the other end given too: the curve between the two (`graph::trace_between`)
                let t = match arg(&args, "to") {
                    Some(to) => {
                        let (tx, ty) = to.split_once(':').ok_or("to=X:Y (values of the axes)")?;
                        let (tx, ty) = (datasheet::graph::tick_value(tx).ok_or("to: X")?, datasheet::graph::tick_value(ty).ok_or("to: Y")?);
                        let end = (g.x.position(tx).ok_or("to: X off the axis")?, g.y.position(ty).ok_or("to: Y off the axis")?);
                        let t = datasheet::graph::trace_between(&img, k, seed, end, &skip, c);
                        if t.path.is_empty() {
                            return Err("no curve joins follow= and to=: they are on different curves, or the way between them leaves the ink or bends sharply (give the ends again, or through= with a point between)".into());
                        }
                        t
                    }
                    None => datasheet::graph::trace_curve_report(&img, k, seed, &skip, c),
                };
                if t.path.is_empty() {
                    return Err("no curve within 6 points of follow=".into());
                }
                // where it ran together with another line: a guess along the slope there, to look at on the page
                for (a, b) in &t.merged {
                    let val = |p: &(f32, f32)| format!("{}:{}", g.x.value(p.0).map_or("-".into(), |v| format!("{v:.4}")), g.y.value(p.1).map_or("-".into(), |v| format!("{v:.4}")));
                    println!("# merged with another line from {} to {} (page {:.1},{:.1} .. {:.1},{:.1})", val(a), val(b), a.0, a.1, b.0, b.1);
                }
                for d in &t.doubtful {
                    let val = |p: &(f32, f32)| format!("{}:{}", g.x.value(p.0).map_or("-".into(), |v| format!("{v:.4}")), g.y.value(p.1).map_or("-".into(), |v| format!("{v:.4}")));
                    println!("# in doubt: another way nearly as cheap leaves the path from {} to {} (page {:.1},{:.1} .. {:.1},{:.1}): which curve the ends are on is not sure", val(&d[0]), val(&d[d.len() - 1]), d[0].0, d[0].1, d[d.len() - 1].0, d[d.len() - 1].1);
                }
                for p in &t.style_changes {
                    println!("# the line changes between dashed and solid at {}:{} (page {:.1},{:.1}): the trace stops there (to= reads past it)", g.x.value(p.0).map_or("-".into(), |v| format!("{v:.4}")), g.y.value(p.1).map_or("-".into(), |v| format!("{v:.4}")), p.0, p.1);
                }
                // `fit`: the trace laid again as one smooth curve on the ink, with few knots (`graph::fit_trace`)
                let path = if args.iter().any(|a| a == "fit") {
                    datasheet::graph::fit_trace(&img, k, &t.path, c)
                } else {
                    t.path.clone()
                };
                if let Some(out) = arg(&args, "overlay") {
                    let doubt: Vec<(f32, f32)> = t.doubtful.iter().flatten().copied().collect();
                    overlay(&img, k, bx, &[(&t.path, [0, 120, 255]), (&path, [230, 0, 0]), (&doubt, [255, 150, 0])], out)?;
                }
                return print_path(&path);
            }
            for v in arg(&args, "at").unwrap_or("").split(',').filter_map(datasheet::graph::tick_value) {
                if rows {
                    let skip: Vec<Rect> = ds.words(p).iter().map(|w| w.rect).collect();
                    let vals = g.curve_values_at(&img, k, v, bx.x0, bx.x1, &skip);
                    println!("{v}\t{}", vals.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join("\t"));
                    continue;
                }
                let skip: Vec<Rect> = ds.words(p).iter().map(|w| w.rect).collect();
                let vals = if let Some(c) = colour {
                    let x = g.x.position(v).ok_or("at= off the axis")?;
                    datasheet::graph::curve_crossings_of(&img, k, x, top - 1.0, bottom + 1.0, &skip, c).into_iter().filter_map(|y| g.y.value(y)).collect()
                } else if args.iter().any(|a| a == "keepthin") {
                    g.curve_values_keep_thin(&img, k, v, top - 1.0, bottom + 1.0, &skip)
                } else {
                    g.curve_values(&img, k, v, top - 1.0, bottom + 1.0, &skip)
                };
                println!("{v}\t{}", vals.iter().map(|x| format!("{x:.5}")).collect::<Vec<_>>().join("\t"));
            }
        }
        // accuracy FILE [fig=N]: the curves read off the picture of each figure whose curves the PDF draws as lines,
        // against those lines (`datasheet::accuracy`): one line a figure (tools/ds_compare.py accuracy reads them)
        "accuracy" => {
            let figs = ds.figures();
            let only = arg(&args, "fig");
            for f in &figs {
                let n = datasheet::plot_read::figure_number(&f.caption);
                if only.is_some_and(|o| n.as_deref() != Some(o)) {
                    continue;
                }
                let Ok((_, _, plot)) = ds.read_figure_plot(f, datasheet::graph::Colour::Any, false, true) else { continue };
                let lines = ds.vector_curves(f.page, plot.frame);
                let truth = datasheet::accuracy::truth_curves(&lines, plot.frame);
                // (the lines taken for curves where the page is read by its lines: thinner ones, leaders, left out)
                let taken = datasheet::graph::plot_lines(&lines, plot.frame).len();
                if truth.is_empty() {
                    continue;
                }
                let read: Vec<Vec<(f32, f32)>> = plot.curves.iter().map(|c| c.path.clone()).collect();
                let a = datasheet::accuracy::measure(&truth, &read);
                let cover = a.curves.iter().map(|c| c.cover).sum::<f32>() / a.curves.len() as f32;
                let p95 = a.curves.iter().filter(|c| c.read.is_some()).map(|c| c.p95).fold(0.0, f32::max);
                println!(
                    "fig {}\tp.{}\ttruth {}\tread {}\tmatched {}\textra {}\tcover {:.3}\tmean {:.3}\tp95max {:.3}\tlines {}",
                    n.as_deref().unwrap_or("?"),
                    f.page + 1,
                    truth.len(),
                    read.len(),
                    a.matched(),
                    a.extra,
                    cover,
                    a.mean(),
                    p95,
                    taken
                );
            }
        }
        // curves FILE fig=N [noaxes] [points] [values] [picture] [nogrid=OUT.png] [overlay=OUT.png]: the plot read whole
        // (`datasheet::plot_curves::read_plot_lines`: the page's own lines where it draws its curves so): every curve, its ends in page points, dashed or not and its name, in
        // colours in the overlay
        "curves" => {
            let (p, b, frame) = locate(&ds, &args)?;
            let frame = frame.ok_or("curves needs fig=N (the plot's frame)")?;
            let img = ds.render(p, 4.0)?;
            let k = img.width as f32 / ds.page_size(p).map_or(1.0, |s| s.0);
            // the axes read off the tick labels place the grid's lines and give the values (noaxes: without them)
            let figs = the_figure(&ds, &args)?;
            let axes = if args.iter().any(|a| a == "noaxes") { None } else { arg(&args, "fig").or(arg(&args, "plot")).and_then(|_| figs.as_ref()).and_then(|(f, _)| ds.figure_axes(f)) };
            // (`picture`: read off the picture even where the page draws its curves as lines)
            let plot = if args.iter().any(|a| a == "picture") {
                datasheet::plot_curves::read_plot(&img, k, frame, ds.words(p), axes.as_ref(), datasheet::graph::Colour::Any)
            } else {
                datasheet::plot_curves::read_plot_lines(&img, k, frame, ds.words(p), axes.as_ref(), datasheet::graph::Colour::Any, &ds.vector_curves(p, frame))
            };
            if let Some(g) = &plot.grid {
                eprintln!("# grid at x {:?}\n# grid at y {:?}", g.xs.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>(), g.ys.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>());
            }
            // nogrid=OUT.png: the picture with the grid taken out (datasheet::gridmask::without_grid; all_curves does so
            // when the grid is about as wide as the curves)
            if let Some(out) = arg(&args, "nogrid") {
                let clean = datasheet::gridmask::without_grid(&img, k, frame, datasheet::graph::Colour::Any, plot.grid.as_ref());
                overlay(&clean, k, b.unwrap_or(frame), &[], out)?;
            }
            for l in &plot.labels {
                eprintln!("# label \"{}\" at ({:.1}, {:.1})-({:.1}, {:.1})", l.text, l.rect.x0, l.rect.y0, l.rect.x1, l.rect.y1);
            }
            const COLOURS: [[u8; 3]; 8] = [[230, 0, 0], [0, 120, 255], [0, 170, 0], [255, 150, 0], [170, 0, 200], [0, 190, 190], [120, 80, 0], [255, 0, 150]];
            for (n, c) in plot.curves.iter().enumerate() {
                let (f, l) = (c.path[0], c.path[c.path.len() - 1]);
                let name = c.name.as_ref().map_or(String::new(), |t| format!(" \"{t}\""));
                println!("curve {n}: {} points{} from ({:.1}, {:.1}) to ({:.1}, {:.1}){name}", c.path.len(), if c.dashed { ", dashed" } else { "" }, f.0, f.1, l.0, l.1);
                // `points`: every point (tools/ds_compare.py compares them)
                if args.iter().any(|a| a == "points") {
                    println!("  {}", c.path.iter().map(|p| format!("{:.1},{:.1}", p.0, p.1)).collect::<Vec<_>>().join(" "));
                }
                // `values`: a dozen points as values of the axes
                if args.iter().any(|a| a == "values") && !c.values.is_empty() {
                    let step = (c.values.len() / 12).max(1);
                    println!("  values {}", c.values.iter().step_by(step).map(|v| format!("{:.4e}:{:.4e}", v.0, v.1)).collect::<Vec<_>>().join(" "));
                }
            }
            if let Some(out) = arg(&args, "overlay") {
                let paths: Vec<(&[(f32, f32)], [u8; 3])> = plot.curves.iter().enumerate().map(|(n, c)| (c.path.as_slice(), COLOURS[n % 8])).collect();
                overlay(&img, k, b.unwrap_or(frame), &paths, out)?;
            }
        }
        // plots FILE [PAGE]: the plots found by their frames, with their titles
        "plots" => {
            let pages = args.get(2).and_then(|p| p.parse::<usize>().ok()).map_or(0..ds.page_count(), |p| p.max(1) - 1..p);
            for p in pages {
                for (n, (f, r)) in ds.page_plots(p).iter().enumerate() {
                    let axes = if ds.figure_axes(f).is_some() { "" } else { " [axes not read: read with x=LO..HI y=LO..HI]" };
                    println!("p.{} plot={} {} ({:.0},{:.0},{:.0},{:.0}){axes}", p + 1, n + 1, f.caption, r.x0, r.y0, r.x1, r.y1);
                }
            }
        }
        // read FILE (fig=N | fig=WORDS | PAGE plot=N) [curve=NAME] at=V1,V2,.. [rows]: the curves' values, ready for a readings file:
        // the axes from the tick labels put on the grid, the curves named by their labels and arrows
        "read" => {
            let Some((f, given)) = the_figure(&ds, &args)? else { return Err("read FILE fig=N | fig=WORDS | PAGE plot=N".into()) };
            let img = ds.render(f.page, 4.0)?;
            let k = img.width as f32 / ds.page_size(f.page).map_or(1.0, |s| s.0);
            let frame = given.or_else(|| plot_frame(&img, k, f.area)).ok_or("no frame of a plot there (ds trace with box=)")?;
            // x=LO..HI y=LO..HI [xlog] [ylog]: what the frame's edges are, when the numbers at the axes cannot be read
            let edges = |key: &str, a: f32, b: f32| -> Option<datasheet::axes::ReadAxis> {
                let (lo, hi) = arg(&args, key)?.split_once("..")?;
                let (lo, hi) = (lo.parse::<f64>().ok()?, hi.parse::<f64>().ok()?);
                let log = args.iter().any(|a| *a == format!("{key}log"));
                if log && let Some(t) = datasheet::plot_read::log_lines(&frame_lines(&img, k, frame, key == "x"), lo, hi, key == "x") {
                    let off = datasheet::plot_read::unevenness(&t);
                    if off > 2.0 {
                        println!("# the {key} axis is drawn unevenly (a line {off:.1} pt from its logarithm): every value is taken at its own line");
                    }
                    return Some(datasheet::axes::ReadAxis { ticks: t.iter().map(|t| (t.at, format!("{}", (t.value * 1e9).round() / 1e9))).collect(), log, prefix: 1.0 });
                }
                Some(datasheet::axes::ReadAxis { ticks: vec![(a, format!("{lo}")), (b, format!("{hi}"))], log: args.iter().any(|a| *a == format!("{key}log")), prefix: 1.0 })
            };
            let (axes, moved) = match (edges("x", frame.x0, frame.x1), edges("y", frame.y1, frame.y0)) {
                (Some(x), Some(y)) => (datasheet::axes::ReadAxes { x, y }, 0.0),
                _ => ds.axes_on_grid(&f, ds.figure_axes(&f).ok_or("the axes' numbers could not be read: give the frame's edges, x=0..1.4 y=0.01..100 ylog")?),
            };
            let plot = datasheet::plot_curves::read_plot_lines(&img, k, frame, ds.words(f.page), Some(&axes), datasheet::graph::Colour::Any, &ds.vector_curves(f.page, frame));
            let ends = |a: &datasheet::axes::ReadAxis| format!("{}..{}{}", a.ticks.first().map_or("?", |t| &t.1), a.ticks.last().map_or("?", |t| &t.1), if a.log { " log" } else { "" });
            println!("# p.{} \"{}\": x {}, y {} (labels moved onto the grid by {moved:.1} pt)", f.page + 1, f.caption, ends(&axes.x), ends(&axes.y));
            let rows = args.iter().any(|a| a == "rows");
            let at: Vec<f64> = arg(&args, "at").unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect();
            let plain = |t: &str| t.to_lowercase().replace([' ', '°', '℃'], "");
            let want = arg(&args, "curve").map(plain);
            // "25" is not the 125 °C curve, nor the -25 °C one
            let named = |name: &str, w: &str| {
                let name = plain(name);
                name.match_indices(w).any(|(i, _)| {
                    let (before, after) = (name[..i].chars().last(), name[i + w.len()..].chars().next());
                    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
                    !(w.starts_with(|c: char| c.is_ascii_digit()) && (digit(before) || matches!(before, Some('-' | '−' | '.')))) && !(w.ends_with(|c: char| c.is_ascii_digit()) && digit(after))
                })
            };
            let mut shown = 0;
            for (n, c) in plot.curves.iter().enumerate() {
                let name = c.name.clone().unwrap_or_default();
                if want.as_ref().is_some_and(|w| !named(&name, w) && n.to_string() != *w) {
                    continue;
                }
                if c.values.is_empty() {
                    continue;
                }
                shown += 1;
                let values: Vec<(f64, f64)> = if rows { c.values.iter().map(|v| (v.1, v.0)).collect() } else { c.values.clone() };
                let logs = if rows { (axes.y.log, axes.x.log) } else { (axes.x.log, axes.y.log) };
                let at: Vec<f64> = if at.is_empty() { values.iter().step_by((values.len() / 12).max(1)).map(|v| v.0).collect() } else { at.clone() };
                let points: Vec<String> = at
                    .iter()
                    .filter_map(|&v| match crossings(&values, v, logs).as_slice() {
                        [] => None,
                        ys => Some(ys.iter().map(|y| if rows { format!("[{:.4e}, {v}]", y) } else { format!("[{v}, {:.4e}]", y) }).collect::<Vec<_>>().join(" | ")),
                    })
                    .collect();
                println!("{n} \"{name}\"{} {}", if c.dashed { " dashed" } else { "" }, points.join(", "));
            }
            if shown == 0 {
                return Err(format!("no such curve; the plot has: {}", plot.curves.iter().enumerate().map(|(n, c)| format!("{n} \"{}\"", c.name.clone().unwrap_or_default())).collect::<Vec<_>>().join(", ")));
            }
        }
        // dashes FILE (PAGE box= | fig=N) [stroke=PT] [overlay=OUT.png]: the dashed and dotted curves found as rows of
        // short strokes (`datasheet::dashes`), the dashes red and the gaps to cross blue in the overlay
        "dashes" => {
            let (p, b, frame) = locate(&ds, &args)?;
            let area = frame.or(b).ok_or("dashes needs box=x0,y0,x1,y1 or fig=N")?;
            let img = ds.render(p, 4.0)?;
            let k = img.width as f32 / ds.page_size(p).map_or(1.0, |s| s.0);
            let stroke: f32 = arg(&args, "stroke").and_then(|s| s.parse().ok()).unwrap_or(1.0);
            let skip: Vec<Rect> = ds.words(p).iter().map(|w| w.rect).collect();
            let rows = datasheet::dashes::dash_rows(&img, k, area, datasheet::graph::Colour::Any, &skip, stroke);
            let seg = |a: (f32, f32), b: (f32, f32)| -> Vec<(f32, f32)> {
                let n = ((b.0 - a.0).hypot(b.1 - a.1) / 0.2).ceil().max(1.0) as usize;
                (0..=n).map(|i| (a.0 + (b.0 - a.0) * i as f32 / n as f32, a.1 + (b.1 - a.1) * i as f32 / n as f32)).collect()
            };
            let (mut red, mut blue) = (vec![], vec![]);
            for (n, r) in rows.iter().enumerate() {
                let (f, l) = (r.dashes[0].a, r.dashes[r.dashes.len() - 1].b);
                let mut lens: Vec<f32> = r.dashes.iter().map(|d| d.len).collect();
                lens.sort_by(f32::total_cmp);
                println!("row {n}: {} {} from ({:.1}, {:.1}) to ({:.1}, {:.1}), length {:.2} pt (median)", r.dashes.len(), if r.dashes.iter().all(|d| d.dot) { "dots" } else { "dashes" }, f.0, f.1, l.0, l.1, lens[lens.len() / 2]);
                for d in &r.dashes {
                    red.extend(seg(d.a, d.b));
                }
                for g in &r.gaps {
                    blue.extend(seg(g.0, g.1));
                }
            }
            if let Some(out) = arg(&args, "overlay") {
                overlay(&img, k, b.unwrap_or(area), &[(&red, [230, 0, 0]), (&blue, [0, 120, 255])], out)?;
            }
        }
        "colours" => {
            let (p, b, frame) = locate(&ds, &args)?;
            let b = frame.or(b).ok_or("colours needs box=x0,y0,x1,y1 (the plot) or fig=N")?;
            let img = ds.render(p, 4.0)?;
            let k = img.width as f32 / ds.page_size(p).map_or(1.0, |s| s.0);
            for (c, n) in datasheet::graph::curve_colours(&img, k, b) {
                println!("{:02x}{:02x}{:02x}	{n}", c[0], c[1], c[2]);
            }
            println!("(trace ... follow=X:Y colour=RRGGBB, or `pale`)");
        }
        "grid" => {
            let (p, b, frame) = locate(&ds, &args)?;
            let img = ds.render(p, 4.0)?;
            let k = img.width as f32 / ds.page_size(p).map_or(1.0, |s| s.0);
            // the plot's frame: from fig=, else found in the box, else the box itself (the plot inside its frame)
            let b = b.ok_or("grid needs box=x0,y0,x1,y1 (the plot) or fig=N")?;
            let (frame, found) = match frame.or_else(|| plot_frame(&img, k, b)) {
                Some(f) => (f, true),
                None => (b, false),
            };
            if found {
                println!("frame: box={:.1},{:.1},{:.1},{:.1}", frame.x0, frame.y0, frame.x1, frame.y1);
            }
            for (name, vertical) in [("x (vertical lines)", true), ("y (horizontal lines)", false)] {
                let lines = if found { frame_lines(&img, k, frame, vertical) } else { datasheet::graph::grid_lines(&img, k, frame, vertical) };
                println!("{name}: {}", lines.iter().map(|(c, w)| format!("{c:.1}{}", if *w > 0.9 { "*" } else { "" })).collect::<Vec<_>>().join(" "));
            }
            println!("(* = thick: usually the decades or the labelled lines; trace ... xgrid=V1,V2,.. | LO..HI, ygrid= the same)");
        }
        other => return Err(format!("unknown command {other}")),
    }
    Ok(())
}

/// `svg`: a chart saved as SVG (a maker's product page), read like `trace ... strokes`: the axes from the tick labels named
/// in x= and y=, then every curve's colour and ends, and with at= its values there (with `rows`, at= is a vertical value).
fn svg(args: &[String], file: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let page = datasheet::svg::read(&text)?;
    let b = rect(arg(args, "box")).unwrap_or_else(|| page.extent());
    let labels: Vec<_> = number_labels(&page.words).into_iter().filter(|l| inside(&Some(b), l.1, l.2)).collect();
    let axis = |key: &str, horizontal: bool| -> Result<Axis, String> {
        let mut ticks = vec![];
        for t in arg(args, key).unwrap_or("").split(',').filter(|s| !s.is_empty()) {
            let same = labels.iter().filter(|l| l.0 == t);
            let l = if horizontal { same.max_by(|a, b| a.2.total_cmp(&b.2)) } else { same.min_by(|a, b| a.1.total_cmp(&b.1)) };
            let l = l.ok_or_else(|| format!("no label '{t}' (labels: {})", labels.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join(" ")))?;
            ticks.push(Tick { at: if horizontal { l.1 } else { l.2 }, value: datasheet::graph::tick_value(t).ok_or("label")? });
        }
        let a = Axis { log: args.iter().any(|a| a == if horizontal { "xlog" } else { "ylog" }), ticks };
        for v in a.misplaced() {
            eprintln!("warning: {key} tick {v} is off the line the other ticks make");
        }
        a.problem().map_or(Ok(a.clone()), |e| Err(format!("{key} axis: {e}")))
    };
    let g = Graph { page: 0, x: axis("x", true)?, y: axis("y", false)?, points: vec![] };
    let rows = args.iter().any(|a| a == "rows");
    let ats: Vec<f64> = arg(args, "at").unwrap_or("").split(',').filter_map(datasheet::graph::tick_value).collect();
    for (n, c) in datasheet::graph::vector_curves(&page.strokes(), &[], b).iter().enumerate() {
        let vals: Vec<(f64, f64)> = c.points.iter().filter_map(|q| g.value_at(q.0, q.1)).collect();
        let (first, last) = (vals.first().copied().unwrap_or_default(), vals.last().copied().unwrap_or_default());
        println!("# curve {n}: {} {} points, {}, from {:.4}:{:.4} to {:.4}:{:.4}", page.colour_of(c).unwrap_or("?"), vals.len(), if c.dashed { "dashed" } else { "solid" }, first.0, first.1, last.0, last.1);
        if ats.is_empty() {
            continue;
        }
        let out: Vec<String> = ats
            .iter()
            .map(|&v| {
                let hit = if rows { g.y.position(v).and_then(|y| c.x_at(y)).and_then(|x| g.x.value(x)) } else { g.x.position(v).and_then(|x| c.y_at(x)).and_then(|y| g.y.value(y)) };
                format!("{v}:{}", hit.map_or("-".to_string(), |h| format!("{h:.4}")))
            })
            .collect();
        println!("{}", out.join(" "));
    }
    Ok(())
}

/// `overlay=OUT.png`: the box of the page's picture with each path drawn over it in its colour (a dot every point of
/// the path, 3 pixels across), to see on the page whether the trace kept to the curve meant.
fn overlay(img: &datasheet::PageImage, k: f32, b: Rect, paths: &[(&[(f32, f32)], [u8; 3])], out: &str) -> Result<(), String> {
    let mut pic = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.rgba.clone()).ok_or("picture")?;
    for (path, c) in paths {
        for &(x, y) in path.iter() {
            for (dx, dy) in (-1i32..=1).flat_map(|dx| (-1i32..=1).map(move |dy| (dx, dy))) {
                let (px, py) = ((x * k) as i32 + dx, (y * k) as i32 + dy);
                if px >= 0 && py >= 0 && (px as u32) < pic.width() && (py as u32) < pic.height() {
                    pic.put_pixel(px as u32, py as u32, image::Rgba([c[0], c[1], c[2], 255]));
                }
            }
        }
    }
    let (x0, y0) = (((b.x0 * k).max(0.0)) as u32, ((b.y0 * k).max(0.0)) as u32);
    let (x1, y1) = (((b.x1 * k) as u32).min(pic.width()), ((b.y1 * k) as u32).min(pic.height()));
    image::imageops::crop_imm(&pic, x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)).to_image().save(out).map_err(|e| e.to_string())
}
