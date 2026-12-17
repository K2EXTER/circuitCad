use super::*;

fn axis(log: bool, ticks: &[(f32, f64)]) -> Axis {
    Axis { log, ticks: ticks.iter().map(|&(at, value)| Tick { at, value }).collect() }
}

#[test]
fn a_log_axis_from_two_decades_reads_in_between_and_beyond() {
    // 1 mA at 100 pt, 100 mA at 300 pt (one decade per 100 pt)
    let a = axis(true, &[(300.0, 0.1), (100.0, 0.001)]);
    assert!((a.value(200.0).unwrap() - 0.01).abs() < 1e-12);
    assert!((a.value(150.0).unwrap() / 10f64.powf(-2.5) - 1.0).abs() < 1e-9);
    assert!((a.value(400.0).unwrap() - 1.0).abs() < 1e-9, "beyond the last tick the end pair goes on");
    assert!((a.position(0.01).unwrap() - 200.0).abs() < 1e-4);
}

#[test]
fn a_linear_axis_that_grows_downwards_on_the_page() {
    // a vertical axis: 0 V at the bottom (y = 500), 1 V at the top (y = 100)
    let a = axis(false, &[(500.0, 0.0), (100.0, 1.0)]);
    assert!((a.value(300.0).unwrap() - 0.5).abs() < 1e-12);
    assert!((a.position(0.25).unwrap() - 400.0).abs() < 1e-4);
}

#[test]
fn more_ticks_follow_a_grid_that_is_not_exactly_logarithmic() {
    // labels at 1, 2, 5, 10 placed evenly (as on the 2N3906's Figure 15): with all four, 3 is read between 2 and 5
    let a = axis(true, &[(0.0, 1.0), (100.0, 2.0), (200.0, 5.0), (300.0, 10.0)]);
    let v = a.value(150.0).unwrap();
    assert!((v - (2.0f64 * 5.0).sqrt()).abs() < 1e-9, "{v}");
    // with only the ends, the same place would read 4.6 (a plain log axis)
    assert!((axis(true, &[(0.0, 1.0), (300.0, 10.0)]).value(200.0).unwrap() - 4.6416).abs() < 1e-3);
}

#[test]
fn axes_that_cannot_be_used_say_why() {
    assert!(axis(false, &[(0.0, 1.0)]).problem().unwrap().contains("2 つ以上"));
    assert!(axis(true, &[(0.0, 0.0), (100.0, 10.0)]).problem().unwrap().contains("0 以下"));
    assert!(axis(false, &[(0.0, 1.0), (100.0, 3.0), (200.0, 2.0)]).problem().unwrap().contains("入れ違い"));
    assert!(axis(false, &[(0.0, 1.0), (0.5, 3.0)]).problem().unwrap().contains("同じ位置"));
    assert_eq!(axis(false, &[(0.0, 1.0)]).value(3.0), None);
}

#[test]
fn points_come_out_as_values_in_the_order_of_x() {
    let g = Graph { page: 0, x: axis(false, &[(100.0, 0.0), (500.0, 1.0)]), y: axis(true, &[(400.0, 0.001), (100.0, 1.0)]), points: vec![(400.0, 100.0), (200.0, 300.0)] };
    let v = g.values().unwrap();
    assert!((v[0].0 - 0.25).abs() < 1e-9 && (v[0].1 - 0.01).abs() < 1e-9, "{v:?}");
    assert!((v[1].0 - 0.75).abs() < 1e-9 && (v[1].1 - 1.0).abs() < 1e-9, "{v:?}");
}

#[test]
fn curves_are_found_and_grid_frame_and_labels_are_not() {
    // 100 x 100 points at 1 pixel per point: a grey grid line at y = 30, a black frame line at y = 90, a black
    // curve y = x / 2 + 20 (2 px thick), and a black blob (a label "25°C") at y = 60 inside a word box
    let (w, h) = (100usize, 100usize);
    let mut rgba = vec![255u8; w * h * 4];
    let mut put = |x: usize, y: usize, v: u8| {
        let i = (y * w + x) * 4;
        rgba[i..i + 3].copy_from_slice(&[v, v, v]);
    };
    for x in 0..w {
        put(x, 30, 150);
        put(x, 90, 0);
        let y = x / 2 + 20;
        put(x, y, 0);
        put(x, y + 1, 0);
    }
    for x in 40..50 {
        for y in 58..63 {
            put(x, y, 0);
        }
    }
    let img = crate::PageImage { width: w, height: h, rgba };
    let label = crate::Rect { x0: 40.0, y0: 58.0, x1: 50.0, y1: 63.0 };
    let c = curve_crossings(&img, 1.0, 44.0, 0.0, 99.0, &[label]);
    assert_eq!(c, vec![42.5], "the curve at x = 44 (rows 42 and 43); not the grid, the frame or the label");
    // where the curve runs over the grey grid line, it is still found
    assert_eq!(curve_crossings(&img, 1.0, 20.0, 0.0, 99.0, &[]), vec![30.5]);
}

type Curves = Vec<(&'static str, fn(f32) -> f32)>;

/// A 200 x 120 point graph at 2 pixels per point: grey grid, black frame (10..190, 10..110), two black lines
/// crossing in an X at x = 110, a red wave across both, and a steep exponential (crossing all three) that lies on
/// the bottom frame at first. Each curve is 1.5 points thick.
fn crossing_curves() -> (crate::PageImage, Curves) {
    let k = 2.0f32;
    let (w, h) = (400usize, 240usize);
    let mut rgba = vec![255u8; w * h * 4];
    let mut put = |x: i64, y: i64, c: [u8; 3]| {
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            let i = (y as usize * w + x as usize) * 4;
            rgba[i..i + 3].copy_from_slice(&c);
        }
    };
    for g in (20..190).step_by(20) {
        for t in 0..h as i64 {
            put((g as f32 * k) as i64, t, [170, 170, 170]);
        }
        for t in 0..w as i64 {
            put(t, (g as f32 * k * 0.6) as i64, [170, 170, 170]);
        }
    }
    let curves: Curves = vec![
        ("up", |x| 100.0 - 0.4 * (x - 10.0)),
        ("down", |x| 20.0 + 0.4 * (x - 10.0)),
        ("red", |x| 60.0 + 20.0 * (x / 20.0).sin()),
        ("exp", |x| 110.0 - ((x - 120.0) / 10.0).exp()),
    ];
    for (name, f) in &curves {
        let c = if *name == "red" { [220, 30, 30] } else { [0, 0, 0] };
        let mut x = 10.0f32;
        while x <= 190.0 {
            let y = f(x);
            if (10.0..=110.0).contains(&y) {
                for dx in -2..=2 {
                    for dy in -2..=2 {
                        if dx * dx + dy * dy <= 2 {
                            put((x * k) as i64 + dx, (y * k) as i64 + dy, c);
                        }
                    }
                }
            }
            x += 0.02;
        }
    }
    for t in (10.0 * k) as i64..=(190.0 * k) as i64 {
        put(t, (10.0 * k) as i64, [0, 0, 0]);
        put(t, (110.0 * k) as i64, [0, 0, 0]);
    }
    for t in (10.0 * k) as i64..=(110.0 * k) as i64 {
        put((10.0 * k) as i64, t, [0, 0, 0]);
        put((190.0 * k) as i64, t, [0, 0, 0]);
    }
    (crate::PageImage { width: w, height: h, rgba }, curves)
}

#[test]
fn a_curve_is_followed_through_crossings_to_the_frame() {
    let (img, curves) = crossing_curves();
    let f = |name: &str| curves.iter().find(|c| c.0 == name).unwrap().1;
    for (name, seed_x) in [("up", 30.0), ("down", 130.0), ("red", 30.0)] {
        let c = f(name);
        let path = trace_curve(&img, 2.0, (seed_x, c(seed_x) + 2.0), &[]);
        let (x0, x1) = (path[0].0, path[path.len() - 1].0);
        assert!(x0 < 14.0 && x1 > 186.0, "{name}: from {x0} to {x1}: {:?}", &path[path.len().saturating_sub(12)..]);
        // on its own curve all the way: the X at 110 and the curves crossing it do not make it change lines. Where
        // two lines overlap (or the red one is painted over part of the black stroke), the centre lies off by up to 1.5
        // points for a moment.
        let off: Vec<_> = path.iter().filter(|p| (p.1 - c(p.0)).abs() >= 0.75).map(|p| (p.0, p.1, c(p.0))).collect();
        assert!(off.iter().all(|p| (p.1 - p.2).abs() < 2.0) && off.len() * 15 < path.len(), "{name}: {off:?}");
    }
}

#[test]
fn a_steep_curve_leaves_the_frame_and_climbs_to_the_top() {
    let (img, curves) = crossing_curves();
    let c = curves.iter().find(|c| c.0 == "exp").unwrap().1;
    let path = trace_curve(&img, 2.0, (150.0, c(150.0)), &[]);
    let (first, last) = (path[0], path[path.len() - 1]);
    // where it lies on the bottom frame, the frame is not taken for the curve (it leaves the frame near x = 124)
    assert!(first.0 > 105.0, "started at {first:?}: {:?}", spread_along(&path, 30));
    assert!(last.1 < 16.0, "ended at {last:?}");
    // near the curve (by distance: on the steep part a column's run is long)
    for &(x, y) in &path {
        let d = (0..=2000).map(|i| 10.0 + i as f32 * 0.09).map(|t| ((t - x).powi(2) + (c(t) - y).powi(2)).sqrt()).fold(f32::MAX, f32::min);
        assert!(d < 1.5, "({x}, {y}) is {d} from the curve");
    }
    // points spread along it by length: the steep end gets as many as the flat start
    let pts = spread_along(&path, 10);
    assert_eq!(pts.len(), 10);
    assert_eq!(pts[0], first);
    assert!((pts[9].0 - last.0).abs() < 1e-3 && (pts[9].1 - last.1).abs() < 1e-3);
    assert!(pts.iter().filter(|p| p.1 < 60.0).count() >= 4, "{pts:?}");
}

/// A 200 x 120 point picture at 2 pixels per point: a dashed curve (4 points of ink, 2 of gap, 1.5 thick), a solid
/// line of the same stroke crossing it, and a filled arrowhead whose tip touches it.
fn dashed_with_crossing() -> (crate::PageImage, fn(f32) -> f32) {
    let k = 2.0f32;
    let (w, h) = (400usize, 240usize);
    let mut rgba = vec![255u8; w * h * 4];
    let mut put = |x: f32, y: f32| {
        for dx in -1..=1 {
            for dy in -1..=1 {
                let (px, py) = ((x * k) as i64 + dx, (y * k) as i64 + dy);
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let i = (py as usize * w + px as usize) * 4;
                    rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
                }
            }
        }
    };
    let c: fn(f32) -> f32 = |x| 105.0 - 0.006 * (x - 15.0).powi(2);
    let (mut x, mut s) = (15.0f32, 0.0f32);
    while x <= 140.0 {
        if s % 6.0 < 4.0 {
            put(x, c(x));
        }
        let x2 = x + 0.02;
        s += (x2 - x).hypot(c(x2) - c(x));
        x = x2;
    }
    let mut x = 10.0f32;
    while x <= 190.0 {
        put(x, 20.0 + 0.45 * x);
        x += 0.02;
    }
    // the arrowhead: tip on the curve at x = 110, 8 points long, pointing at it from the lower right
    let (tx, ty) = (110.0f32, c(110.0));
    for i in 0..=80 {
        let d = i as f32 / 10.0;
        for j in -(i as i32)..=(i as i32) {
            put(tx + d * 0.7 + j as f32 * 0.035, ty + d * 0.7 - j as f32 * 0.035);
        }
    }
    (crate::PageImage { width: w, height: h, rgba }, c)
}

#[test]
fn a_hermite_curve_goes_through_its_knots() {
    let knots = [(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)];
    let h = hermite(&knots, 10);
    assert_eq!(h.len(), 21);
    for (i, q) in knots.iter().enumerate() {
        let p = h[i * 10];
        assert!((p.0 - q.0).abs() < 1e-4 && (p.1 - q.1).abs() < 1e-4, "{p:?} {q:?}");
    }
    // smooth through the middle knot: the top of the arch
    assert!(h[9].1 < 5.0 && h[11].1 < 5.0);
}

#[test]
fn a_curve_laid_on_the_ink_keeps_to_a_dashed_curve_through_a_crossing_and_an_arrowhead() {
    let (img, c) = dashed_with_crossing();
    // rough points, by eye: up to 2.5 points off
    // by eye, up to 1.5 points off: the ends and one point at the bend
    let knots = [(16.0, c(16.0) + 1.5), (70.0, c(70.0) - 1.0), (138.0, c(138.0) - 1.5)];
    let path = fit_curve(&img, 2.0, &knots, Colour::Any, 4.0);
    let worst = path.iter().filter(|p| p.0 > 18.0 && p.0 < 136.0).map(|p| (p.1 - c(p.0)).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.6, "{worst} points off the curve: {:?}", path.iter().filter(|p| (p.1 - c(p.0)).abs() > 0.6).map(|p| (p.0, p.1 - c(p.0))).collect::<Vec<_>>());
    // through the gaps the curve goes on: no point far from it between the ends
    assert!(path.first().unwrap().0 < 18.0 && path.last().unwrap().0 > 136.0);
    // a trace of it point by point, laid on the ink again: still on the curve
    let t = trace_curve_report(&img, 2.0, (30.0, c(30.0)), &[], Colour::Any);
    let fitted = fit_trace(&img, 2.0, &t.path, Colour::Any);
    let on = fitted.iter().filter(|p| (p.1 - c(p.0)).abs() < 0.8).count();
    assert!(on * 10 >= fitted.len() * 9, "{on} of {} on the curve", fitted.len());
}

#[test]
fn points_a_little_off_go_to_the_nearest_line_not_to_the_one_with_more_ink() {
    // a dashed line and a solid one 4 points below it, both 1.5 points thick, 2 pixels per point
    let k = 2.0f32;
    let (w, h) = (400usize, 240usize);
    let mut rgba = vec![255u8; w * h * 4];
    let dashed = |x: f32| 40.0 + 0.3 * x;
    let mut x = 10.0f32;
    while x <= 190.0 {
        for (y, on) in [(dashed(x), x % 6.0 < 4.0), (dashed(x) + 4.0, true)] {
            for d in [-0.5f32, 0.0, 0.5] {
                let (px, py) = ((x * k) as usize, ((y + d) * k) as usize);
                if on {
                    rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
                }
            }
        }
        x += 0.05;
    }
    let img = crate::PageImage { width: w, height: h, rgba };
    // 1.5 points off towards the solid line (2.5 from it): nearer the dashed one
    let knots = [(20.0, dashed(20.0) + 1.5), (100.0, dashed(100.0) + 1.5), (180.0, dashed(180.0) + 1.5)];
    let path = fit_curve(&img, k, &knots, Colour::Any, 4.0);
    let worst = path.iter().filter(|p| p.0 > 22.0 && p.0 < 178.0).map(|p| (p.1 - dashed(p.0)).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.6, "{worst} points off the dashed line");
}

#[test]
fn a_dashed_curve_traced_into_a_solid_line_stops_where_the_style_changes() {
    let (img, c) = dashed_with_crossing();
    // from the left end along the dashes: past the crossing it may run into the solid line; it does not go on
    // along it (a few points past the change at most)
    let t = trace_curve_report(&img, 2.0, (25.0, c(25.0)), &[], Colour::Any);
    let solid = |p: &(f32, f32)| (p.1 - (20.0 + 0.45 * p.0)).abs() < 1.0 && (p.1 - c(p.0)).abs() > 3.0;
    assert!(t.path.iter().filter(|p| solid(p)).count() < 15, "went along the solid line: {:?}", t.style_changes);
    assert!(t.path.iter().filter(|p| (p.1 - c(p.0)).abs() < 1.5).count() * 10 > t.path.len() * 9);
}

#[test]
fn a_curve_between_two_ends_given_is_the_curve_through_both() {
    let (img, c) = dashed_with_crossing();
    let t = trace_between(&img, 2.0, (20.0, c(20.0)), (135.0, c(135.0)), &[], Colour::Any);
    let (first, last) = (t.path[0], t.path[t.path.len() - 1]);
    assert!((first.0 - 20.0).abs() < 2.0 && (last.0 - 135.0).abs() < 2.0, "from {first:?} to {last:?}");
    let off = t.path.iter().filter(|p| (p.1 - c(p.0)).abs() > 1.5).count();
    assert!(off * 20 < t.path.len(), "{off} of {} off the curve", t.path.len());
    // an end on another line: the two traces do not meet, and nothing is made up
    let other = trace_between(&img, 2.0, (20.0, c(20.0)), (180.0, 20.0 + 0.45 * 180.0), &[], Colour::Any);
    assert!(other.path.iter().all(|p| (p.1 - c(p.0)).abs() < 2.0 || p.0 > 90.0), "{:?}", other.path.len());
}

#[test]
fn a_curve_between_two_ends_keeps_to_its_dashes_past_an_arrow_to_a_solid_line_beside_it() {
    // a dashed curve (1.5 points thick) and a solid one 3.5 points below it; an arrow (a thin line, half a point)
    // from the solid one to the dashed one with its head on the dashes; a thin grid line just left of the start
    let k = 2.0f32;
    let (w, h) = (400usize, 300usize);
    let mut rgba = vec![255u8; w * h * 4];
    let mut put = |x: f32, y: f32| {
        let (px, py) = ((x * k) as usize, (y * k) as usize);
        if px < w && py < h {
            rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
        }
    };
    let dashed = |x: f32| 140.0 - 0.004 * (x - 10.0).powi(2);
    let mut x = 10.0f32;
    let mut s = 0.0f32;
    while x <= 180.0 {
        for d in [-0.5f32, 0.0, 0.5] {
            if s % 6.0 < 3.5 {
                put(x, dashed(x) + d);
            }
            put(x, dashed(x) + 3.5 + d);
        }
        let x2 = x + 0.02;
        s += (x2 - x).hypot(dashed(x2) - dashed(x));
        x = x2;
    }
    // the arrow: from the solid curve at x = 80 up and to the right to the dashes at x = 95, head 3 points long
    let (from, tip) = ((80.0f32, dashed(80.0) + 3.5), (95.0f32, dashed(95.0)));
    for i in 0..=400 {
        let f = i as f32 / 400.0;
        put(from.0 + (tip.0 - from.0) * f, from.1 + (tip.1 - from.1) * f);
    }
    let (ux, uy) = ((tip.0 - from.0) / 15.0f32.hypot(tip.1 - from.1), (tip.1 - from.1) / 15.0f32.hypot(tip.1 - from.1));
    for i in 0..=60 {
        let d = i as f32 / 20.0;
        for j in -(i as i32)..=(i as i32) {
            put(tip.0 - ux * d - uy * j as f32 * 0.02, tip.1 - uy * d + ux * j as f32 * 0.02);
        }
    }
    // the grid line, 1.5 points left of the start
    for i in 0..400 {
        put(18.5, 60.0 + i as f32 * 0.25);
    }
    let img = crate::PageImage { width: w, height: h, rgba };
    // the start clicked between the grid line and the dashes, nearer the grid line (0.4 points from it, 1.4 from
    // the dashes' edge)
    let t = trace_between(&img, k, (18.9, 137.5), (170.0, dashed(170.0)), &[], Colour::Any);
    assert!(!t.path.is_empty());
    // on the dashes all along (through the arrowhead, a blob of ink on them, a little off), never on the solid line
    let off = t.path.iter().filter(|p| (p.1 - dashed(p.0)).abs() > 1.5).count();
    assert!(off * 20 < t.path.len(), "{off} of {} off the dashed curve: {:?}", t.path.len(), t.path.iter().find(|p| (p.1 - dashed(p.0)).abs() > 1.5));
    assert!(t.path.iter().all(|p| (p.1 - dashed(p.0)).abs() < 2.5), "on the solid line");
    assert!((t.path[0].1 - dashed(t.path[0].0)).abs() < 1.0, "started off the dashes at {:?}", t.path[0]);
}

#[test]
fn a_curve_between_two_ends_goes_over_its_peak_far_past_the_ends_not_along_a_grid_line_under_it() {
    // a curve 1 point thick with its peak 49 points above its ends (past the first box searched, 25 points round
    // the ends), and a grid line half a point thick crossing it below the peak (a shorter way between the ends)
    let k = 2.0f32;
    let (w, h) = (400usize, 300usize);
    let mut rgba = vec![255u8; w * h * 4];
    let mut put = |x: f32, y: f32| {
        let (px, py) = ((x * k) as usize, (y * k) as usize);
        if px < w && py < h {
            rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
        }
    };
    let curve = |x: f32| 60.0 + 0.01 * (x - 100.0).powi(2);
    let mut x = 20.0f32;
    while x <= 180.0 {
        for d in [-0.5f32, 0.0, 0.25] {
            put(x, curve(x) + d);
        }
        x += 0.02;
    }
    for i in 0..720 {
        put(10.0 + i as f32 * 0.25, 95.0);
    }
    let img = crate::PageImage { width: w, height: h, rgba };
    let t = trace_between(&img, k, (30.0, curve(30.0)), (170.0, curve(170.0)), &[], Colour::Any);
    assert!(!t.path.is_empty(), "no path");
    assert!(t.path.iter().all(|p| (p.1 - curve(p.0)).abs() < 1.5), "off the curve at {:?}", t.path.iter().find(|p| (p.1 - curve(p.0)).abs() >= 1.5));
    assert!(t.path.iter().any(|p| p.1 < 61.0), "not over the peak");
}

#[test]
fn two_curves_crossing_twice_at_a_slant_leave_the_stretch_between_in_doubt_and_two_apart_do_not() {
    // a straight curve and a bowed one crossing it twice at about 20 degrees (x = 37 and 163), both 1 point thick
    let k = 2.0f32;
    let (w, h) = (400usize, 300usize);
    let draw = |bowed: bool| {
        let mut rgba = vec![255u8; w * h * 4];
        let mut put = |x: f32, y: f32| {
            let (px, py) = ((x * k) as usize, (y * k) as usize);
            if px < w && py < h {
                rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
            }
        };
        let mut x = 10.0f32;
        while x <= 190.0 {
            // the other curve: bowed across the straight one, or 15 points below it all along
            let other = if bowed { 112.0 - 0.003 * (x - 100.0).powi(2) } else { 115.0 };
            for d in [-0.5f32, 0.0, 0.25] {
                put(x, 100.0 + d);
                put(x, other + d);
            }
            x += 0.02;
        }
        crate::PageImage { width: w, height: h, rgba }
    };
    let t = trace_between(&draw(true), k, (20.0, 100.0), (180.0, 100.0), &[], Colour::Any);
    assert!(!t.path.is_empty() && t.path.iter().all(|p| (p.1 - 100.0).abs() < 1.5), "not along the straight curve");
    assert!(!t.doubtful.is_empty(), "no doubt");
    // the doubt is the bowed curve between the crossings
    assert!(t.doubtful.iter().flatten().any(|p| p.1 > 108.0 && (p.0 - 100.0).abs() < 20.0), "{:?}", t.doubtful);
    let t = trace_between(&draw(false), k, (20.0, 100.0), (180.0, 100.0), &[], Colour::Any);
    assert!(!t.path.is_empty() && t.doubtful.is_empty(), "{:?}", t.doubtful);
}

#[test]
fn a_seed_beside_a_steep_curve_starts_on_it() {
    let (img, curves) = crossing_curves();
    let c = curves.iter().find(|c| c.0 == "exp").unwrap().1;
    // 2 points to the right of the steep part, where its own column has no ink (nor any other line within 6)
    let y = 60.0;
    let x = 120.0 + 10.0 * (110.0f32 - y).ln();
    let path = trace_curve(&img, 2.0, (x + 2.0, y), &[]);
    assert!(path.iter().any(|p| p.1 < 20.0) && path.iter().any(|p| p.1 > 90.0), "{} points", path.len());
    // near the curve (by distance: on the steep part a small step across is a large one up)
    for &(x, y) in &path {
        let d = (0..=2000).map(|i| 10.0 + i as f32 * 0.09).map(|t| ((t - x).powi(2) + (c(t) - y).powi(2)).sqrt()).fold(f32::MAX, f32::min);
        assert!(d < 1.5, "({x}, {y}) is {d} from the curve");
    }
}

#[test]
fn no_curve_near_the_seed_traces_nothing() {
    let (img, _) = crossing_curves();
    assert!(trace_curve(&img, 2.0, (150.0, 230.0 / 2.0 + 5.0), &[]).is_empty());
}

#[test]
fn tick_labels_are_read_as_printed() {
    for (t, v) in [("10", 10.0), ("0.1", 0.1), ("1.0E-3", 1e-3), ("10m", 0.01), ("1µ", 1e-6), ("100k", 1e5), ("\u{2212}5", -5.0), ("1,000", 1000.0)] {
        assert_eq!(tick_value(t), Some(v), "{t}");
    }
    for t in ["mA", "VF", "", "Fig."] {
        assert_eq!(tick_value(t), None, "{t}");
    }
}

#[cfg(test)]
mod reading_tests {
    use super::*;

    /// A white picture of `w` × `h` points at 1 pixel per point, with `draw` putting grey levels or colours.
    fn picture(w: usize, h: usize, draw: impl Fn(&mut dyn FnMut(usize, usize, [u8; 3]))) -> crate::PageImage {
        let mut rgba = vec![255u8; w * h * 4];
        draw(&mut |x, y, c| {
            let i = (y * w + x) * 4;
            rgba[i..i + 3].copy_from_slice(&c);
        });
        crate::PageImage { width: w, height: h, rgba }
    }

    /// A pale grey curve (grey 126, as Lite-On draws them) beside a lighter grid line and a black curve: the plain trace
    /// does not see it, the pale one follows it end to end and keeps off the grid and the black curve.
    #[test]
    fn a_pale_curve_is_followed_in_its_own_grey() {
        let img = picture(200, 120, |put| {
            for x in 10..190 {
                put(x, 60, [200, 200, 200]);
                // the pale curve y = 100 - x / 3 (2 px thick), and a black one 20 below it
                let y = 100 - x / 3;
                for d in 0..2 {
                    put(x, y + d, [126, 126, 126]);
                    if y + 20 + d < 120 {
                        put(x, y + 20 + d, [0, 0, 0]);
                    }
                }
            }
        });
        let seed = (100.0, 67.0);
        assert!(trace_curve(&img, 1.0, seed, &[]).iter().all(|p| (p.1 - (100.0 - p.0 / 3.0 + 20.5)).abs() < 2.0), "the plain trace takes the black curve or nothing");
        let c = colour_near(&img, 1.0, seed).unwrap();
        assert_eq!(c, [126, 126, 126]);
        let path = trace_pale(&img, 1.0, seed, &[]);
        assert!(path.first().unwrap().0 < 15.0 && path.last().unwrap().0 > 185.0, "{:?} .. {:?}", path.first(), path.last());
        assert!(path.iter().all(|p| (p.1 - (100.0 - (p.0 as i32 / 3) as f32 + 0.5)).abs() < 1.5), "off the pale curve");
        // the colours drawn: the grey of the grid, the pale curve and the black one are told apart
        let colours = curve_colours(&img, 1.0, crate::Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 120.0 });
        assert_eq!(colours.len(), 3, "{colours:?}");
        assert!(colours.iter().any(|c| c.0 == [126, 126, 126]));
    }

    #[test]
    fn a_tick_off_the_others_line_and_off_the_grid_is_told() {
        let axis = |ticks: &[(f32, f64)], log| Axis { log, ticks: ticks.iter().map(|&(at, value)| Tick { at, value }).collect() };
        // 0 .. 10 every 40 points, but the "6" taken from the graph beside (at 300 instead of 340)
        let a = axis(&[(100.0, 0.0), (180.0, 2.0), (260.0, 4.0), (300.0, 6.0), (420.0, 8.0)], false);
        // (the 8 is no help either: with the 6 wrong, only the 6 is off the line the others make)
        assert_eq!(a.misplaced(), vec![6.0]);
        assert!(axis(&[(100.0, 0.0), (180.0, 2.0), (260.0, 4.0), (340.0, 6.0)], false).misplaced().is_empty());
        // a log axis: 1, 10, 100, 1000 every 50 points, all in place; and 1, 2, 5, 10 placed evenly is not judged
        assert!(axis(&[(0.0, 1.0), (50.0, 10.0), (100.0, 100.0), (150.0, 1000.0)], true).misplaced().is_empty());
        assert!(axis(&[(0.0, 1.0), (100.0, 2.0), (200.0, 5.0), (300.0, 10.0)], true).misplaced().is_empty());
        // the grid lines every 80 points: the 6 at 300 sits on none
        let lines: Vec<(f32, f32)> = (0..5).map(|k| (100.0 + 80.0 * k as f32, 0.5)).collect();
        assert_eq!(a.off_grid(&lines), vec![(6.0, 40.0)]);
        assert!(a.off_grid(&[]).is_empty());
    }

    #[test]
    fn a_max_curve_is_moved_onto_the_tables_typ() {
        // VT max against IT: 1.3 V at 1 A, 1.65 V at 5 A, 2.2 V at 20 A (x volts, y amps); the table's typ is 1.4 V at 5 A
        let max = [(1.3, 1.0), (1.65, 5.0), (2.2, 20.0)];
        let typ = shifted(&max, Shift { across: true, at: 5.0, to: 1.4, times: false }).unwrap();
        assert!(typ.iter().zip(&max).all(|(t, m)| (t.0 - (m.0 - 0.25)).abs() < 1e-12 && t.1 == m.1), "{typ:?}");
        // at 10 A, between the points on the log of the current: a third of the way from 5 A to 20 A is not halfway
        let mid = shifted(&max, Shift { across: true, at: 10.0, to: 2.0, times: false }).unwrap();
        assert!((mid[1].0 - (1.65 + 2.0 - (1.65 + 0.5 * 0.55))).abs() < 1e-9, "{mid:?}");
        // a capacitance scaled to the table's value at 10 V
        let c = shifted(&[(1.0, 100.0), (10.0, 40.0)], Shift { across: false, at: 10.0, to: 30.0, times: true }).unwrap();
        assert!((c[0].1 - 75.0).abs() < 1e-9 && (c[1].1 - 30.0).abs() < 1e-9, "{c:?}");
        assert_eq!(shifted(&max, Shift { across: true, at: 50.0, to: 1.0, times: false }).unwrap_err(), "50 が曲線の範囲 (1〜20) の外です。曲線のある所の値を入れてください");
        assert_eq!(short(0.774323199), "0.7743");
        assert_eq!(short(1234.6), "1235");
    }
}

/// A line 1.5 points wide drawn smooth (each pixel as grey as the share of it the line covers, as a PDF is drawn), its
/// centre at a slant between the pixels: points laid 0.3 points off it (as reading the pixels puts them) go back to
/// the centre within a twentieth of a point.
#[test]
fn the_centre_of_a_smooth_line_is_found_finer_than_its_pixels() {
    let k = 4.0;
    let (w, h) = (800usize, 400usize);
    let centre = |x: f32| 50.37 + 0.13 * x;
    let mut img = crate::PageImage { width: w, height: h, rgba: vec![255; w * h * 4] };
    for py in 0..h {
        for px in 0..w {
            // the share of the pixel within 0.75 points of the line, by 4 by 4 samples
            let mut on = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let (x, y) = ((px as f32 + (sx as f32 + 0.5) / 4.0) / k, (py as f32 + (sy as f32 + 0.5) / 4.0) / k);
                    let d = (y - centre(x)).abs() / (1.0f32 + 0.13 * 0.13).sqrt();
                    if d <= 0.75 && (20.0..=180.0).contains(&x) {
                        on += 1;
                    }
                }
            }
            let v = 255 - (255 * on / 16) as u8;
            let i = (py * w + px) * 4;
            img.rgba[i..i + 3].copy_from_slice(&[v, v, v]);
        }
    }
    let path: Vec<(f32, f32)> = (0..=100).map(|i| (40.0 + i as f32, centre(40.0 + i as f32) + 0.3)).collect();
    let fine = centre_line(&img, k, &path, Colour::Any, 1.5);
    let off = fine.iter().map(|p| (p.1 - centre(p.0)).abs() * (1.0f32 + 0.13 * 0.13).sqrt().recip()).fold(0.0f32, f32::max);
    assert!(off < 0.05, "the farthest off the centre: {off}");
}
