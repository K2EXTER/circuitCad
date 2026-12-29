//! Words of a page and a search over them.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, Paint, SoftMask,
    interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{BezPath, Point, Rect as KRect};

/// A rectangle on a page in points, origin at the top left of the page as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    /// Whether the point (page points) is inside, edges included.
    pub fn contains(&self, p: (f32, f32)) -> bool {
        self.x0 <= p.0 && p.0 <= self.x1 && self.y0 <= p.1 && p.1 <= self.y1
    }

    /// How far the point (page points) is from the rectangle: 0 inside.
    pub fn distance_to(&self, p: (f32, f32)) -> f32 {
        (self.x0 - p.0).max(p.0 - self.x1).max(0.0).hypot((self.y0 - p.1).max(p.1 - self.y1).max(0.0))
    }

    fn union(self, o: Rect) -> Rect {
        Rect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
}

/// A run of letters with no gap, and where it is on the page.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub rect: Rect,
    /// Where the letters sit on the line (points from the top), to tell which words share a line.
    baseline: f32,
    /// Font size (points).
    pub(crate) em: f32,
    /// Where each character of `text` starts (points from the left of the page).
    xs: Vec<f32>,
    /// The colour its first letter is filled with (RGB; black for a word read another way): TDK's catalog prints the
    /// part numbers not recommended for new designs in grey and the others in blue.
    pub color: [u8; 3],
}

/// Characters that end a name inside a word (Japanese data sheets run a list of part numbers together).
fn is_separator(c: char) -> bool {
    c.is_whitespace() || ",;/()[]{}<>:|\u{3001}\u{3002}\u{FF0C}\u{FF1B}\u{FF0F}\u{FF08}\u{FF09}\u{300C}\u{300D}\u{30FB}".contains(c)
}

impl Word {
    /// A word read some other way (by the OCR off a picture): the characters evenly spread over its box, the font as
    /// high as the box.
    pub(crate) fn plain(text: &str, rect: Rect) -> Word {
        Word::on_line(text, rect, rect.y1)
    }

    /// [`Word::plain`] on a given baseline (the words of one OCR line share it, though "g" and "p" reach lower).
    pub(crate) fn on_line(text: &str, rect: Rect, baseline: f32) -> Word {
        let n = text.chars().count().max(1) as f32;
        let xs = (0..text.chars().count()).map(|i| rect.x0 + (rect.x1 - rect.x0) * i as f32 / n).collect();
        Word { text: text.into(), rect, baseline, em: (rect.y1 - rect.y0).max(1.0), xs, color: [0; 3] }
    }

    /// A word for tests: the characters evenly spread over the rectangle, a 8 point font.
    #[cfg(test)]
    pub(crate) fn for_test(text: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> Word {
        let n = text.chars().count().max(1) as f32;
        let xs = (0..text.chars().count()).map(|i| x0 + (x1 - x0) * i as f32 / n).collect();
        Word { text: text.into(), rect: Rect { x0, y0, x1, y1 }, baseline: y1, em: 8.0, xs, color: [0; 3] }
    }

    /// The piece of the word at horizontal place `x` between separators: the part number under the pointer in
    /// "LM393B,LM2903B,LM193". None when the place is on a separator.
    pub fn token_at(&self, x: f32) -> Option<&str> {
        self.token_span_at(x).map(|t| t.0)
    }

    /// [`Word::token_at`] with where the token starts and ends on the line (points from the left of the page): a tick
    /// label of a graph is placed by its own centre, not the centre of the run of labels it was read with.
    pub fn token_span_at(&self, x: f32) -> Option<(&str, f32, f32)> {
        let chars: Vec<(usize, char)> = self.text.char_indices().collect();
        let n = chars.len();
        if n == 0 || self.xs.len() != n {
            return Some((self.text.as_str(), self.rect.x0, self.rect.x1));
        }
        let i = self.xs.iter().rposition(|&s| s <= x).unwrap_or(0);
        if is_separator(chars[i].1) {
            return None;
        }
        let (mut a, mut b) = (i, i);
        while a > 0 && !is_separator(chars[a - 1].1) {
            a -= 1;
        }
        while b + 1 < n && !is_separator(chars[b + 1].1) {
            b += 1;
        }
        let end = chars.get(b + 1).map_or(self.text.len(), |c| c.0);
        let x1 = self.xs.get(b + 1).copied().unwrap_or(self.rect.x1);
        Some((&self.text[chars[a].0..end], self.xs[a], x1))
    }

    pub(crate) fn baseline(&self) -> f32 {
        self.baseline
    }

    pub(crate) fn em(&self) -> f32 {
        self.em
    }

    /// The pieces of the word between separators.
    pub fn tokens(&self) -> impl Iterator<Item = &str> {
        self.text.split(is_separator).filter(|t| !t.is_empty())
    }
}

/// One letter as the page draws it.
struct Letter {
    text: String,
    x: f64,
    baseline: f64,
    em: f64,
    advance: f64,
    color: [u8; 3],
}

/// A glyph drawn without a letter it stands for (a font without its Unicode table: Rubycon's tables): which font
/// and which of its glyphs.
pub(crate) type GlyphKey = (u128, u32);

/// A line the page strokes (a graph's curve, a grid line, a frame): its points in page points from the top left (a
/// curve's segments by their ends), its width and whether it is dashed.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub points: Vec<(f32, f32)>,
    pub width: f32,
    pub dashed: bool,
}

/// A shape the page fills (a curve drawn as its outline, the dashes of a dashed curve): its outlines in page points.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub outlines: Vec<Vec<(f32, f32)>>,
}

#[derive(Default)]
struct Collector {
    letters: Vec<Letter>,
    strokes: Vec<Stroke>,
    fills: Vec<Fill>,
    boxes: Vec<Rect>,
    /// Glyphs without Unicode, each as a letter of the Private Use Area (`U+E000` + its place in `keys`).
    blind: Vec<Letter>,
    keys: Vec<GlyphKey>,
}

/// The first character of the Private Use Area: a glyph without Unicode is written as this plus its number.
pub(crate) const BLIND_BASE: u32 = 0xE000;

/// One step of a path in page points, its curves cut into short straight pieces.
enum Flat {
    Move((f32, f32)),
    Line((f32, f32)),
    Close,
}

/// The path in page points with its Bézier curves flattened (to 0.05 pt): Infineon draws its graphs' curves as a few
/// Béziers, and their end points alone would cut the corners by whole volts.
fn flat(path: &BezPath, props: &DrawProps<'_>, mut f: impl FnMut(Flat)) {
    use hayro::kurbo::PathEl;
    let page = props.transform * path.clone();
    let at = |p: Point| (p.x as f32, p.y as f32);
    hayro::kurbo::flatten(page.elements().iter().copied(), 0.05, |el| match el {
        PathEl::MoveTo(p) => f(Flat::Move(at(p))),
        PathEl::LineTo(p) => f(Flat::Line(at(p))),
        PathEl::ClosePath => f(Flat::Close),
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });
}

impl Device<'_> for Collector {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'_>, mode: &DrawMode) {
        if let DrawMode::Fill(_) = mode {
            let mut outlines: Vec<Vec<(f32, f32)>> = vec![];
            flat(path, &props, |el| match el {
                Flat::Move(q) => outlines.push(vec![q]),
                Flat::Line(q) => {
                    if let Some(o) = outlines.last_mut() {
                        o.push(q);
                    }
                }
                Flat::Close => {}
            });
            outlines.retain(|o| o.len() >= 3);
            // a filled upright rectangle: a pad of a footprint drawing (ST's grey ones), kept for `land_drawn`
            for o in outlines.iter().filter(|o| (4..=5).contains(&o.len())) {
                let on = |v: f32, a: f32, b: f32| (v - a).abs() < 0.3 || (v - b).abs() < 0.3;
                let r = o.iter().fold(Rect { x0: f32::MAX, y0: f32::MAX, x1: f32::MIN, y1: f32::MIN }, |r, p| Rect { x0: r.x0.min(p.0), y0: r.y0.min(p.1), x1: r.x1.max(p.0), y1: r.y1.max(p.1) });
                let (w, h) = (r.x1 - r.x0, r.y1 - r.y0);
                if (3.0..150.0).contains(&w) && (3.0..150.0).contains(&h) && o.iter().all(|p| on(p.0, r.x0, r.x1) && on(p.1, r.y0, r.y1)) {
                    self.boxes.push(r);
                }
            }
            // a filled rectangle or a dot is no curve: only shapes with some points are kept
            if outlines.iter().map(Vec::len).sum::<usize>() >= 12 {
                self.fills.push(Fill { outlines });
            }
            return;
        }
        let (DrawMode::Stroke(s) | DrawMode::FillAndStroke(_, s)) = mode else { return };
        // the width in page points: the transform's scale on a unit length
        let unit = ((props.transform * Point::new(1.0, 0.0)) - (props.transform * Point::ZERO)).hypot() as f32;
        let dashed = s.dash_array.iter().any(|d| *d > 0.0);
        let mut points: Vec<(f32, f32)> = vec![];
        let flush = |pts: &mut Vec<(f32, f32)>, out: &mut Vec<Stroke>| {
            if pts.len() >= 2 {
                out.push(Stroke { points: std::mem::take(pts), width: s.line_width * unit, dashed });
            }
            pts.clear();
        };
        let strokes = &mut self.strokes;
        flat(path, &props, |el| match el {
            Flat::Move(q) => {
                flush(&mut points, strokes);
                points.push(q);
            }
            Flat::Line(q) => points.push(q),
            Flat::Close => {
                if let Some(&first) = points.first() {
                    points.push(first);
                }
            }
        });
        flush(&mut points, &mut self.strokes);
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        let color = match &props.paint {
            Paint::Color(c) => {
                let [r, g, b, _] = c.to_rgba().to_rgba8();
                [r, g, b]
            }
            Paint::Pattern(_) => [0; 3],
        };
        for g in run.glyphs() {
            let t = props.transform * g.transform();
            let p = t * Point::ZERO;
            if slanted(t * Point::new(1.0, 0.0) - p) {
                continue;
            }
            // the glyph space is 1/1000 of the font size
            let unit = ((t * Point::new(0.0, 1.0)) - p).hypot() * 1000.0;
            let adv = match &**g {
                Glyph::Outline(o) => o.advance_width().map(f64::from),
                Glyph::Type3(_) => None,
            };
            let advance = match adv {
                Some(a) => ((t * Point::new(a, 0.0)) - p).hypot(),
                None => unit * 0.5,
            };
            let text = match g.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => {
                    if let Glyph::Outline(o) = &**g {
                        let key = (o.font_cache_key(), o.glyph_id().to_u32());
                        let n = self.keys.iter().position(|k| *k == key).unwrap_or_else(|| {
                            self.keys.push(key);
                            self.keys.len() - 1
                        });
                        if let Some(c) = char::from_u32(BLIND_BASE + n as u32) {
                            self.blind.push(Letter { text: c.to_string(), x: p.x, baseline: p.y, em: unit, advance, color });
                        }
                    }
                    continue;
                }
            };
            self.letters.push(Letter { text, x: p.x, baseline: p.y, em: unit, advance, color });
        }
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
}

/// A glyph set at a slant (its baseline 10° or more from across or up and down): the letters of a watermark written
/// corner to corner over the page ("NOT RECOMMENDED FOR NEW DESIGNS" over MPS's MP1584). Not text of the page: each of
/// its letters would be a word of its own among the page's words (a stray "E" in a table, "IG" beside a label).
fn slanted(dir: hayro::kurbo::Vec2) -> bool {
    if dir.hypot() == 0.0 {
        return false;
    }
    let deg = dir.y.atan2(dir.x).to_degrees().rem_euclid(90.0);
    deg.min(90.0 - deg) >= 10.0
}

/// The words of a page: those printed as text, and those drawn with glyphs that have no Unicode (their letters are
/// `BLIND_BASE` + a number for each glyph of the page).
pub(crate) struct PageText {
    pub words: Vec<Word>,
    pub blind: Vec<Word>,
    pub strokes: Vec<Stroke>,
    pub fills: Vec<Fill>,
    /// The upright rectangles the page fills.
    pub boxes: Vec<Rect>,
}

/// Reads the words of a page.
pub(crate) fn read_words(page: &Page<'_>) -> PageText {
    let (w, h) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(
        page.initial_transform(true).to_kurbo(),
        KRect::new(0.0, 0.0, w as f64, h as f64),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut c = Collector::default();
    interpret_page(page, &mut ctx, &mut c);
    PageText { words: group(&c.letters), blind: group(&c.blind), strokes: c.strokes, fills: c.fills, boxes: c.boxes }
}

/// Joins letters that follow each other on one baseline into words.
fn group(letters: &[Letter]) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    // the open word and the right edge of its last letter
    let mut cur: Option<(Word, f64)> = None;
    for l in letters {
        if l.text.chars().all(|c| c.is_whitespace()) {
            out.extend(cur.take().map(|(w, _)| w));
            continue;
        }
        let em = l.em.max(1.0);
        let joins = cur.as_ref().is_some_and(|(w, right)| {
            let same_line = (l.baseline - f64::from(w.baseline)).abs() <= 0.3 * em;
            let gap = l.x - right;
            same_line && (-0.6 * em..=0.2 * em).contains(&gap)
        });
        if !joins {
            out.extend(cur.take().map(|(w, _)| w));
        }
        let rect = Rect { x0: l.x as f32, y0: (l.baseline - 0.8 * em) as f32, x1: (l.x + l.advance) as f32, y1: (l.baseline + 0.2 * em) as f32 };
        // a letter that is several characters (a ligature) spreads them over its width
        let count = l.text.chars().count().max(1);
        let starts = (0..count).map(|k| (l.x + l.advance * k as f64 / count as f64) as f32);
        match cur.as_mut() {
            Some((w, right)) => {
                w.text.push_str(&l.text);
                w.xs.extend(starts);
                w.rect = w.rect.union(rect);
                *right = l.x + l.advance;
            }
            None => cur = Some((Word { text: l.text.clone(), rect, baseline: l.baseline as f32, em: em as f32, xs: starts.collect(), color: l.color }, l.x + l.advance)),
        }
    }
    out.extend(cur.take().map(|(w, _)| w));
    out
}

/// Lower case, full width letters to half width, ligatures and the many dashes to plain ones, so that a search
/// finds "fine" written with the one-glyph "fi" ligature, and a full width "Pin" by "pin".
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{FF01}'..='\u{FF5E}' => out.extend(char::from_u32(c as u32 - 0xFEE0).unwrap_or(c).to_lowercase()),
            '\u{2010}'..='\u{2015}' | '\u{2212}' => out.push('-'),
            '\u{FB00}' => out.push_str("ff"),
            '\u{FB01}' => out.push_str("fi"),
            '\u{FB02}' => out.push_str("fl"),
            '\u{FB03}' => out.push_str("ffi"),
            '\u{FB04}' => out.push_str("ffl"),
            '\u{00A0}' | '\u{3000}' => out.push(' '),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// What to look for: one or more words, which must follow each other on a page.
pub struct Query {
    terms: Vec<String>,
}

impl Query {
    /// None for a query with nothing in it.
    pub fn new(text: &str) -> Option<Query> {
        let terms: Vec<String> = normalize(text).split_whitespace().map(String::from).collect();
        if terms.is_empty() { None } else { Some(Query { terms }) }
    }
}

/// A place where the query was found.
#[derive(Clone, Debug)]
pub struct Hit {
    pub page: usize,
    /// The found words (the first to the last, when several).
    pub rect: Rect,
    pub text: String,
    /// The line around it: the words on the same baseline, left to right, cut to a readable length.
    pub context: String,
    /// The line is a row of a table of contents (it runs on in dots to a page number), not the heading itself.
    pub in_contents: bool,
}

pub(crate) fn search(page: usize, words: &[Word], q: &Query) -> Vec<Hit> {
    let norm: Vec<String> = words.iter().map(|w| normalize(&w.text)).collect();
    let n = q.terms.len();
    let mut hits = vec![];
    for i in 0..(words.len() + 1).saturating_sub(n) {
        // a single term may be anywhere in its word ("SOIC" in "SOIC-8"); with several, the first may only end
        // with its term and the last may only start with its term
        let ok = (0..n).all(|k| {
            let w = &norm[i + k];
            let t = q.terms[k].as_str();
            match (n, k) {
                (1, _) => w.contains(t),
                (_, 0) => w.ends_with(t),
                (_, k) if k == n - 1 => w.starts_with(t),
                _ => w == t,
            }
        });
        if !ok {
            continue;
        }
        let found = &words[i..i + n];
        let rect = found.iter().skip(1).fold(found[0].rect, |r, w| r.union(w.rect));
        let text = found.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        let (context, in_contents) = line_around(words, &words[i]);
        hits.push(Hit { page, rect, text, context, in_contents });
    }
    hits
}

fn line_around(words: &[Word], at: &Word) -> (String, bool) {
    let mut row: Vec<&Word> = words.iter().filter(|w| (w.baseline - at.baseline).abs() <= 0.3 * at.em.max(1.0)).collect();
    row.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    let line = row.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    // dot leaders: "....", or the same in the ellipsis or the Japanese middle dot
    let in_contents = ["....", "……", "・・・・"].iter().any(|d| line.contains(d));
    let chars: Vec<char> = line.chars().collect();
    const SHOWN: usize = 70;
    if chars.len() <= SHOWN {
        return (line, in_contents);
    }
    let before: usize = row.iter().take_while(|w| w.rect.x0 < at.rect.x0).map(|w| w.text.chars().count() + 1).sum();
    let from = before.saturating_sub(25).min(chars.len() - SHOWN);
    let cut: String = chars[from..from + SHOWN].iter().collect();
    (format!("{}{cut}{}", if from > 0 { "…" } else { "" }, if from + SHOWN < chars.len() { "…" } else { "" }), in_contents)
}

/// The unit written right after `at` on its line ("0.65" then "mm"), if there is one.
pub(crate) fn unit_after(words: &[Word], at: &Word) -> Option<String> {
    let em = at.em.max(1.0);
    words
        .iter()
        .filter(|w| (w.baseline - at.baseline).abs() <= 0.3 * em && w.rect.x0 >= at.rect.x1 - 1.0 && w.rect.x0 - at.rect.x1 <= 2.0 * em)
        .min_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0))
        .filter(|w| crate::value::is_unit_word(&w.text))
        .map(|w| w.text.trim_matches(['(', ')', '[', ']']).to_string())
}

/// MPS's MP1584 data sheet (`microohm-meter/MP1584EN-LF-Z.pdf`, on the author's PC; skipped elsewhere) has "NOT RECOMMENDED
/// FOR NEW DESIGNS" written corner to corner over each page: its letters are not words of the page (a stray "E" after
/// "Recommended Operating Conditions", "IG" among the ratings), and the page's own text is all there.
#[cfg(test)]
mod watermark {
    #[test]
    fn a_slanted_watermark_is_left_out_of_the_words() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/MP1584EN-LF-Z.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
        let words = ds.words(1);
        let lone: Vec<&str> = words.iter().map(|w| w.text.as_str()).filter(|t| t.chars().count() <= 2 && t.chars().all(|c| c.is_ascii_uppercase())).collect();
        assert!(lone.iter().all(|t| ["SW", "EN", "FB"].contains(t)), "{lone:?}");
        for t in ["ABSOLUTE", "SOIC8E", "Thermal", "θJA"] {
            assert!(words.iter().any(|w| w.text == t), "{t}");
        }
    }

    #[test]
    fn only_glyphs_set_at_a_slant_are_dropped() {
        use hayro::kurbo::Vec2;
        assert!(!super::slanted(Vec2::new(1.0, 0.0)));
        assert!(!super::slanted(Vec2::new(0.0, -1.0)), "an axis title written upward stays");
        assert!(!super::slanted(Vec2::new(-1.0, 0.05)));
        assert!(super::slanted(Vec2::new(1.0, -1.0)), "45°");
        assert!(super::slanted(Vec2::new(1.0, 0.3)));
    }
}
