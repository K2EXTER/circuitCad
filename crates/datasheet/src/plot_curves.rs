//! A plot read whole, in one call: the frame, the axes read off the tick labels, where the grid's lines are, every
//! curve (`curves::all_curves`: dashed or solid), each one's name from the labels and leaders in the plot
//! (`curve_names`), and its points as values of the axes. `ds curves` prints it; a window can show it as it is.

use crate::axes::{ReadAxes, ReadAxis};
use crate::graph::{self, Colour};
use crate::{PageImage, Rect, Word};

/// One curve of a plot: its points (page points), drawn dashed or not, its name from the plot's labels, and its
/// points as values of the axes (empty without axes; the units' prefixes applied: "(mA)" read as amperes).
#[derive(Clone, Debug)]
pub struct PlotCurve {
    pub path: Vec<(f32, f32)>,
    pub dashed: bool,
    pub name: Option<String>,
    pub values: Vec<(f64, f64)>,
}

/// A plot read whole ([`read_plot`]).
#[derive(Clone, Debug)]
pub struct PlotCurves {
    pub frame: Rect,
    pub axes: Option<ReadAxes>,
    pub grid: Option<crate::gridmask::GridPlaces>,
    pub labels: Vec<crate::curve_names::Label>,
    pub curves: Vec<PlotCurve>,
}

impl ReadAxis {
    /// The axis to read values on: each tick at its place, its printed value times the unit's prefix (labels that
    /// are no number are left out).
    pub fn axis(&self) -> graph::Axis {
        let ticks = self.ticks.iter().filter_map(|(at, t)| Some(graph::Tick { at: *at, value: graph::tick_value(t)? * self.prefix })).collect();
        graph::Axis { log: self.log, ticks }
    }
}

/// The plot in `frame` of the page picture `img` (`k` pixels a point), its page's `words`, its `axes` if read: every
/// curve of ink of `colour`, named and in values.
pub fn read_plot(img: &PageImage, k: f32, frame: Rect, words: &[Word], axes: Option<&ReadAxes>, colour: Colour) -> PlotCurves {
    let skip: Vec<Rect> = words.iter().map(|w| w.rect).collect();
    let curves = crate::curves::all_curves_by_colour(img, k, frame, &skip, colour, axes);
    finish(img, k, frame, words, axes, colour, curves)
}

/// [`read_plot`] taking the curves from the page's `lines` where it draws them as vectors (exact: the picture is read
/// for nothing but the names), from the picture where it does not ([`graph::plot_lines`] finds none).
pub fn read_plot_lines(img: &PageImage, k: f32, frame: Rect, words: &[Word], axes: Option<&ReadAxes>, colour: Colour, lines: &[graph::VectorCurve]) -> PlotCurves {
    let from_lines = graph::plot_lines(lines, frame);
    if from_lines.is_empty() {
        return read_plot(img, k, frame, words, axes, colour);
    }
    // (left to right, as the picture's curves are)
    let curves = from_lines
        .into_iter()
        .map(|mut l| {
            if l.points[0].0 > l.points[l.points.len() - 1].0 {
                l.points.reverse();
            }
            crate::curves::Curve { path: l.points, dashed: l.dashed }
        })
        .collect();
    finish(img, k, frame, words, axes, colour, curves)
}

/// The curves found named, in values, with the plot's grid and labels.
fn finish(img: &PageImage, k: f32, frame: Rect, words: &[Word], axes: Option<&ReadAxes>, colour: Colour, curves: Vec<crate::curves::Curve>) -> PlotCurves {
    let names = crate::curve_names::names(img, k, frame, words, &curves, colour, axes);
    let scale = axes.map(|a| (a.x.axis(), a.y.axis())).filter(|(x, y)| x.problem().is_none() && y.problem().is_none());
    let curves = curves
        .into_iter()
        .zip(names)
        .map(|(c, name)| {
            let mut values: Vec<(f64, f64)> = scale.as_ref().map_or(vec![], |(x, y)| c.path.iter().filter_map(|p| Some((x.value(p.0)?, y.value(p.1)?))).collect());
            monotone(&mut values);
            PlotCurve { path: c.path, dashed: c.dashed, name, values }
        })
        .collect();
    PlotCurves {
        frame,
        axes: axes.cloned(),
        grid: axes.map(|a| crate::gridmask::grid_places(img, k, frame, a)),
        labels: crate::curve_names::plot_labels(words, frame),
        curves,
    }
}

/// A curve that goes one way (19 parts in 20 of its rise and fall along it one way, in either coordinate: a diode's
/// current with its voltage, a transfer curve) is made to go that way only: the little backs and forths of reading the
/// ink (a dash's gap, a crossing, an arrowhead) are evened out, the least change in the squares (isotonic regression,
/// the pool-adjacent-violators algorithm of Ayer and others, 1955). A curve with a real peak or dip is left as it is.
pub fn monotone(values: &mut [(f64, f64)]) {
    for axis in 0..2 {
        let get = |p: &(f64, f64)| if axis == 0 { p.0 } else { p.1 };
        let (mut rise, mut fall) = (0.0, 0.0);
        for w in values.windows(2) {
            let d = get(&w[1]) - get(&w[0]);
            if d > 0.0 { rise += d } else { fall -= d }
        }
        let sign = if fall <= 0.05 * rise && rise > 0.0 {
            1.0
        } else if rise <= 0.05 * fall && fall > 0.0 {
            -1.0
        } else {
            continue;
        };
        // pool adjacent violators on sign * value: blocks of (sum, count), merged while one falls below the one before
        let mut blocks: Vec<(f64, usize)> = vec![];
        for p in values.iter() {
            blocks.push((sign * get(p), 1));
            while blocks.len() >= 2 {
                let (b, a) = (blocks[blocks.len() - 1], blocks[blocks.len() - 2]);
                if b.0 / b.1 as f64 >= a.0 / a.1 as f64 {
                    break;
                }
                blocks.pop();
                let last = blocks.len() - 1;
                blocks[last] = (a.0 + b.0, a.1 + b.1);
            }
        }
        let mut i = 0;
        for (sum, n) in blocks {
            for _ in 0..n {
                let v = sign * sum / n as f64;
                if axis == 0 { values[i].0 = v } else { values[i].1 = v }
                i += 1;
            }
        }
    }
}

impl crate::Datasheet {
    /// A figure's plot read whole ([`read_plot`]): its page drawn at 4 pixels a point, the frame found in the figure's
    /// area, the axes read off its tick labels (the OCR when they are pictures). `noaxes`: without the axes (no grid
    /// places, no values). Err when no frame is found.
    /// `picture`: the curves read off the picture even where the page draws them as lines (to measure that reading).
    pub fn read_figure_plot(&self, f: &crate::figures::Figure, colour: Colour, noaxes: bool, picture: bool) -> Result<(PageImage, f32, PlotCurves), String> {
        let f = &self.whole_figure(f);
        let img = self.render(f.page, 4.0)?;
        let k = img.width as f32 / self.page_size(f.page).map_or(1.0, |s| s.0);
        let frame = crate::plot_read::plot_frame(&img, k, f.area).ok_or("グラフの枠が見つかりません (図の枠線が無いか、ほかの線と重なっています)")?;
        let axes = if noaxes { None } else { self.figure_axes(f) };
        let plot = if picture { read_plot(&img, k, frame, self.words(f.page), axes.as_ref(), colour) } else { read_plot_lines(&img, k, frame, self.words(f.page), axes.as_ref(), colour, &self.vector_curves(f.page, frame)) };
        Ok((img, k, plot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_axis_gives_values_with_its_units_prefix() {
        let a = ReadAxis { ticks: vec![(100.0, "0".into()), (200.0, "10".into()), (250.0, "x".into())], log: false, prefix: 1e-3 };
        let axis = a.axis();
        assert_eq!(axis.ticks.len(), 2);
        assert!((axis.value(150.0).unwrap() - 5e-3).abs() < 1e-9);
    }

    #[test]
    fn a_curve_that_goes_one_way_loses_its_little_backs_and_one_with_a_peak_keeps_it() {
        let mut up = vec![(1.0, 1.0), (2.0, 2.0), (3.0, 1.9), (4.0, 4.0), (5.0, 5.0)];
        monotone(&mut up);
        assert!(up.windows(2).all(|w| w[1].1 >= w[0].1), "{up:?}");
        assert!((up[1].1 - 1.95).abs() < 1e-9 && (up[2].1 - 1.95).abs() < 1e-9, "the two pooled: {up:?}");
        // falling the other way too
        let mut down = vec![(1.0, 5.0), (2.0, 4.0), (3.0, 4.1), (4.0, 2.0)];
        monotone(&mut down);
        assert!(down.windows(2).all(|w| w[1].1 <= w[0].1), "{down:?}");
        // a peak (4N35's CTR): left as read
        let peak = vec![(1.0, 1.0), (2.0, 3.0), (3.0, 4.0), (4.0, 3.0), (5.0, 1.5)];
        let mut p = peak.clone();
        monotone(&mut p);
        assert_eq!(p, peak);
    }

    #[test]
    fn a_plot_read_whole_gives_each_curve_named_and_in_values() {
        // k = 2: two rising lines y = 130 - 0.5 (x - 20) and 10 points above, "5 V" just over the upper one's right end;
        // x 0..10 over 20..180, y 0..100 over 140..20
        let k = 2.0;
        let mut img = crate::testpic::page(400, 300);
        crate::testpic::draw(&mut img, k, |x| 130.0 - 0.5 * (x - 20.0), 20.0, 170.0, 1.5);
        crate::testpic::draw(&mut img, k, |x| 120.0 - 0.5 * (x - 20.0), 20.0, 170.0, 1.5);
        let words = vec![Word::plain("5", Rect { x0: 160.0, y0: 32.0, x1: 165.0, y1: 40.0 }), Word::plain("V", Rect { x0: 166.0, y0: 32.0, x1: 170.0, y1: 40.0 })];
        let axes = ReadAxes {
            x: ReadAxis { ticks: vec![(20.0, "0".into()), (180.0, "10".into())], log: false, prefix: 1.0 },
            y: ReadAxis { ticks: vec![(140.0, "0".into()), (20.0, "100".into())], log: false, prefix: 1e-3 },
        };
        let frame = Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 150.0 };
        let plot = read_plot(&img, k, frame, &words, Some(&axes), Colour::Any);
        assert_eq!(plot.curves.len(), 2, "{:?}", plot.curves.iter().map(|c| (c.path[0], c.path[c.path.len() - 1])).collect::<Vec<_>>());
        let upper = plot.curves.iter().min_by(|a, b| a.path[0].1.total_cmp(&b.path[0].1)).unwrap();
        assert_eq!(upper.name.as_deref(), Some("5 V"));
        // the upper line at x = 5 (page 100): page y 80, so 50 m (the prefix of the axis's unit)
        let at = upper.values.iter().min_by(|a, b| (a.0 - 5.0).abs().total_cmp(&(b.0 - 5.0).abs())).unwrap();
        assert!((at.1 - 0.05).abs() < 0.002, "{at:?}");
    }
}
