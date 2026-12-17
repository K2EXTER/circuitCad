use super::*;

/// The IRLML6344's Fig 3 (`microohm-meter/irlml6344.pdf`, on the author's PC; skipped elsewhere): the two transfer
/// curves are a few Béziers each that run past the frame's bottom. Both come back, flattened into many points.
#[cfg(test)]
mod real_pdf_beziers {
    #[test]
    fn bezier_curves_clipped_by_the_frame_are_read() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/irlml6344.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
        let c = ds.vector_curves(2, crate::Rect { x0: 95.0, y0: 435.0, x1: 305.0, y1: 628.0 });
        // the frame (7 points) and the two curves
        let curves: Vec<_> = c.iter().filter(|c| c.points.len() >= 15).collect();
        assert_eq!(curves.len(), 2, "{:?}", c.iter().map(|c| c.points.len()).collect::<Vec<_>>());
        for k in curves {
            // from the bottom edge (y near 609, ID = 0.1 A) up and to the right
            let (a, b) = (k.points.first().unwrap(), k.points.last().unwrap());
            assert!(a.1 > b.1 + 100.0 && b.0 > a.0 + 80.0, "{a:?} {b:?}");
        }
    }
}

/// On a real data sheet (the AO3400A's in `microohm-meter/`, on the author's PC; skipped elsewhere): the axes of
/// Figure 6 (body diode, log current) set from two labels each put the other labels where they are printed.

#[test]
fn labels_of_a_log_graph_line_up_with_its_axis() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/AO3400A_ds.pdf");
    let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
    let all = number_labels(ds.words(2));
    // Figure 6 is the lower right graph: its x labels are 0.0 .. 1.0 under it, its y labels 1.0E-05 .. 1.0E+01
    let find = |t: &str, right: bool| all.iter().filter(|l| l.0 == t && (l.1 > 300.0) == right).max_by(|a, b| a.2.total_cmp(&b.2)).cloned().unwrap_or_else(|| panic!("{t}: {all:?}"));
    let (x02, x08) = (find("0.2", true), find("0.8", true));
    let x = Axis { log: false, ticks: vec![Tick { at: x02.1, value: 0.2 }, Tick { at: x08.1, value: 0.8 }] };
    let (y4, y0) = (find("1.0E-04", true), find("1.0E+00", true));
    let y = Axis { log: true, ticks: vec![Tick { at: y4.2, value: 1e-4 }, Tick { at: y0.2, value: 1.0 }] };
    for (t, v) in [("0.4", 0.4), ("0.6", 0.6), ("1.0", 1.0)] {
        let l = find(t, true);
        let got = x.value(l.1).unwrap();
        assert!((got - v).abs() < 0.005, "{t}: read {got}");
    }
    for (t, v) in [("1.0E-05", 1e-5), ("1.0E-02", 1e-2), ("1.0E+01", 10.0)] {
        let l = find(t, true);
        let got = y.value(l.2).unwrap();
        assert!((got / v).log10().abs() < 0.02, "{t}: read {got}");
    }
    // the two curves (125 °C on the left, 25 °C) read off the picture, the labels inside the plot left out;
    // the values were checked on the rendered figure (125 °C: 0.33 A at 0.5 V, 25 °C: 1.3 mA)
    let img = ds.render(2, 4.0).unwrap();
    let k = img.width as f32 / ds.page_size(2).unwrap().0;
    let skip: Vec<crate::Rect> = ds.words(2).iter().map(|w| w.rect).collect();
    let g = Graph { page: 2, x, y, points: vec![] };
    let at = |v: f64| g.curve_values(&img, k, v, 470.0, 620.0, &skip);
    for (v, want) in [(0.5, vec![0.33, 0.00126]), (0.6, vec![2.1, 0.056]), (0.2, vec![8e-5])] {
        let got = at(v);
        assert_eq!(got.len(), want.len(), "{v}: {got:?}");
        for (a, b) in got.iter().zip(&want) {
            assert!((a / b).log10().abs() < 0.05, "{v}: {got:?}");
        }
    }
    // one click on the 25 °C curve follows it: the same readings come off the traced line, and it does not go over
    // to the 125 °C curve
    let seed = (g.x.position(0.5).unwrap(), g.y.position(0.00126).unwrap());
    let path = trace_curve(&img, k, seed, &skip);
    let read = |v: f64| {
        let px = g.x.position(v).unwrap();
        let p = path.iter().min_by(|a, b| (a.0 - px).abs().total_cmp(&(b.0 - px).abs())).unwrap();
        assert!((p.0 - px).abs() < 1.0, "{v}: the trace does not reach it ({:?} .. {:?})", path[0], path[path.len() - 1]);
        g.y.value(p.1).unwrap()
    };
    for (v, want) in [(0.5, 0.00126), (0.6, 0.056)] {
        let got = read(v);
        assert!((got / want).log10().abs() < 0.05, "{v}: {got}");
    }
    let pts = spread_along(&path, 12);
    assert_eq!(pts.len(), 12);
}
