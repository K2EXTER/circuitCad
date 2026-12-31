//! Opens a data sheet PDF and draws its pages. Pure Rust (hayro), no GUI types.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use std::cell::OnceCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

mod derating;
mod dimensions;
pub mod draft;
pub mod pin_diagram;
pub mod land_drawn;
pub mod land_sides;
pub mod land;
pub mod case_land;
pub mod absmax;
pub mod graph;
pub mod dashes;
pub mod curves;
pub mod gridmask;
pub mod curve_names;
pub mod plot_curves;
pub mod accuracy;
#[cfg(test)]
mod testpic;
pub mod figures;
pub mod axes;
pub mod pick;
pub mod plot_read;
pub mod ocr;
pub mod spec_table;
pub mod thermal;
pub mod companions;
pub mod ordering;
pub mod lineup;
pub mod pin_list;
pub mod lead_pins;
pub mod holes;
pub mod revision;
pub mod rt_table;
pub mod svg;
pub mod zf_chart;
pub mod murata;
pub mod taiyo;
pub mod tdk;
mod glyphs;
mod headings;
mod pin_table;
mod suggest;
mod text;
mod value;
pub use headings::{HEADINGS, Heading};
pub use dimensions::{DrawnLength, Found, PageLength, find_length};
pub use pin_table::{PinCompare, PinDiff, PinDiffKind, Table, compare_pins, guess_columns, io_cells, pin_lines, pins_from, read_table};
pub use suggest::looks_like_part_number;
pub use text::{Fill, Hit, Query, Rect, Stroke, Word, normalize};
pub use value::{Converted, Quantity, Value, convert, is_unit_word, parse_value};

/// Longest side of a drawn page in pixels. The renderer's canvas is 16 bit, and a bigger picture only costs memory.
pub const MAX_SIDE_PX: f32 = 8192.0;

/// An opened PDF.
pub struct Datasheet {
    pdf: Pdf,
    pages: usize,
    /// The words of each page, read the first time they are asked for.
    words: Vec<OnceCell<text::PageText>>,
    /// The words drawn with glyphs that have no Unicode, their letters learned from the OCR (`glyphs::recover`).
    recovered: Vec<OnceCell<Vec<Word>>>,
    /// Pages without text (a scanned PDF) are read by the OCR (`set_ocr`).
    ocr: std::cell::Cell<bool>,
    /// The words the OCR read off each page without text.
    ocr_words: Vec<OnceCell<Vec<Word>>>,
}

/// A drawn page: straight RGBA, 4 bytes per pixel, opaque white background.
pub struct PageImage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Datasheet {
    /// Reads a PDF. The error says in Japanese why it could not be read.
    pub fn open(bytes: Vec<u8>) -> Result<Self, String> {
        let pdf = match catch_unwind(AssertUnwindSafe(|| Pdf::new(bytes))) {
            Ok(Ok(p)) => p,
            Ok(Err(LoadPdfError::Decryption(_))) => return Err("このPDFはパスワードで守られているため、開けません。パスワードなしで開けるPDFを使ってください".into()),
            Ok(Err(LoadPdfError::Invalid)) => return Err("PDFとして読めませんでした。壊れているか、PDFではないファイルです".into()),
            Err(_) => return Err("PDFの読み込み中に失敗しました。ファイルが壊れている可能性があります".into()),
        };
        let pages = pdf.pages().len();
        if pages == 0 {
            return Err("このPDFにはページがありません".into());
        }
        Ok(Self { pdf, pages, words: (0..pages).map(|_| OnceCell::new()).collect(), ocr: std::cell::Cell::new(false), ocr_words: (0..pages).map(|_| OnceCell::new()).collect(), recovered: (0..pages).map(|_| OnceCell::new()).collect() })
    }

    /// Reads a PDF file.
    pub fn open_file(path: &std::path::Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("ファイルを読めませんでした: {e}"))?;
        Self::open(bytes)
    }

    pub fn page_count(&self) -> usize {
        self.pages
    }

    /// Size of a page in points (1/72 inch), rotation applied.
    pub fn page_size(&self, page: usize) -> Option<(f32, f32)> {
        self.pdf.pages().get(page).map(|p| p.render_dimensions())
    }

    /// The words of a page with their places (points from the top left of the page as drawn). For a page that is only
    /// a picture: the words the OCR reads off it when `set_ocr` is on, else none. None for a page that does not exist.
    pub fn words(&self, page: usize) -> &[Word] {
        let text = self.text_words(page);
        if !text.is_empty() || !self.ocr.get() {
            return text;
        }
        let Some(cell) = self.ocr_words.get(page) else { return &[] };
        cell.get_or_init(|| self.read_page_by_ocr(page))
    }

    /// The words printed as text on a page (no OCR).
    pub fn text_words(&self, page: usize) -> &[Word] {
        self.page_text(page).map_or(&[], |t| &t.words)
    }

    fn page_text(&self, page: usize) -> Option<&text::PageText> {
        let cell = self.words.get(page)?;
        Some(cell.get_or_init(|| {
            let pages = self.pdf.pages();
            let empty = || text::PageText { words: vec![], blind: vec![], strokes: vec![], fills: vec![], boxes: vec![] };
            let Some(p) = pages.get(page) else { return empty() };
            catch_unwind(AssertUnwindSafe(|| text::read_words(p))).unwrap_or_else(|_| empty())
        }))
    }

    /// Words a page draws with glyphs that have no Unicode (the font has no table for them), their letters learned
    /// by reading the page with the OCR (`glyphs::recover`): numbers in a table come back exactly. Empty without such
    /// glyphs or without an OCR. Slow the first time (the OCR of the page).
    pub fn recovered_words(&self, page: usize) -> &[Word] {
        let Some(cell) = self.recovered.get(page) else { return &[] };
        cell.get_or_init(|| {
            let Some(t) = self.page_text(page) else { return vec![] };
            // a few glyphs (a logo, a symbol) are not worth the OCR
            if t.blind.iter().map(|w| w.text.chars().count()).sum::<usize>() < 20 {
                return vec![];
            }
            let ocr = self.read_page_by_ocr(page);
            glyphs::recover(&t.blind, &ocr)
        })
    }

    /// The lines a page strokes (`Stroke`): a vector graph's curves can be read from them exactly, without drawing the
    /// page (`graph::curves_in`).
    pub fn strokes(&self, page: usize) -> &[Stroke] {
        self.page_text(page).map_or(&[], |t| &t.strokes)
    }

    /// The upright rectangles a page fills (the pads of a footprint drawing).
    pub fn boxes(&self, page: usize) -> &[Rect] {
        self.page_text(page).map_or(&[], |t| &t.boxes)
    }

    /// The shapes a page fills with many points (`Fill`): curves drawn as their outlines.
    pub fn fills(&self, page: usize) -> &[Fill] {
        self.page_text(page).map_or(&[], |t| &t.fills)
    }

    /// The curves a page draws as vectors inside `area` (`graph::vector_curves`): exact where the pixels of the drawn
    /// page are ambiguous (crossing curves, labels' arrows on them).
    pub fn vector_curves(&self, page: usize, area: Rect) -> Vec<graph::VectorCurve> {
        graph::vector_curves(self.strokes(page), self.fills(page), area)
    }

    /// The words of a page for reading its tables: those printed as text and those recovered (`recovered_words`).
    pub fn table_words(&self, page: usize) -> Vec<Word> {
        let mut w = self.words(page).to_vec();
        w.extend(self.recovered_words(page).iter().cloned());
        w
    }

    /// Reads the pages that have no text with the OCR (a scanned data sheet): each the first time its words are asked
    /// for, a second or so a page.
    pub fn set_ocr(&self, on: bool) {
        self.ocr.set(on);
    }

    pub fn ocr_on(&self) -> bool {
        self.ocr.get()
    }

    /// The page has words printed as text (not only a picture).
    pub fn has_text(&self, page: usize) -> bool {
        !self.text_words(page).is_empty()
    }

    /// The page has been read by the OCR (its words are ready without waiting).
    pub fn ocr_done(&self, page: usize) -> bool {
        self.has_text(page) || self.ocr_words.get(page).is_some_and(|c| c.get().is_some())
    }

    /// The words of a page without text, read off it drawn at 4 pixels per point (8-point letters 32 pixels high) in
    /// tiles the OCR takes. Type the OCR often misreads is put right (`ocr::fix_word`).
    fn read_page_by_ocr(&self, page: usize) -> Vec<Word> {
        let (Some(max), Some((pw, _))) = (ocr::max_side(), self.page_size(page)) else { return vec![] };
        let Ok(img) = self.render(page, 4.0) else { return vec![] };
        let k = img.width as f32 / pw;
        let Some(words) = ocr::read_tiled(&img, max.min(4000), 200) else { return vec![] };
        // the baseline of a line: the lowest bottom of its words without descenders is near it; the median bottom is
        // close enough for telling lines apart
        let mut out = vec![];
        for w in &words {
            let mut bottoms: Vec<f32> = words.iter().filter(|o| o.line == w.line).map(|o| o.y1).collect();
            bottoms.sort_by(|a, b| a.total_cmp(b));
            let base = bottoms[bottoms.len() / 2] / k;
            let text = ocr::fix_word(&w.text);
            out.push(Word::on_line(&text, Rect { x0: w.x0 / k, y0: w.y0 / k, x1: w.x1 / k, y1: w.y1 / k }, base));
        }
        out
    }

    /// The words a page draws as a picture or as lines inside `area` (not as text: a scanned pin drawing, a graph's labels, the
    /// "Pin 1" of a symbol drawn in outlines), read by the OCR (Windows; none elsewhere) at up to 4 pixels per point, in page
    /// points. Words where the page has the same text already are left out (候補 Q13〜Q15).
    pub fn drawn_words_in(&self, page: usize, area: Rect) -> Vec<Word> {
        self.drawn_words_at(page, area, 4.0)
    }

    /// `drawn_words_in` at up to `px_per_pt` (small labels read better larger: 8 for 6-point ones).
    pub fn drawn_words_at(&self, page: usize, area: Rect, px_per_pt: f32) -> Vec<Word> {
        let Some((pw, ph)) = self.page_size(page) else { return vec![] };
        if ocr::max_side().is_none() {
            return vec![];
        }
        let area = Rect { x0: area.x0.max(0.0), y0: area.y0.max(0.0), x1: area.x1.min(pw), y1: area.y1.min(ph) };
        if area.x1 - area.x0 < 4.0 || area.y1 - area.y0 < 4.0 {
            return vec![];
        }
        let k = (2500.0 / (area.x1 - area.x0).max(area.y1 - area.y0)).min(px_per_pt);
        let Ok(img) = self.render(page, k) else { return vec![] };
        let k = img.width as f32 / pw;
        let (cx0, cy0) = ((area.x0 * k) as usize, (area.y0 * k) as usize);
        let (cw, ch) = ((((area.x1 - area.x0) * k) as usize).min(img.width - cx0), (((area.y1 - area.y0) * k) as usize).min(img.height - cy0));
        let mut rgba = Vec::with_capacity(cw * ch * 4);
        for y in cy0..cy0 + ch {
            rgba.extend_from_slice(&img.rgba[(y * img.width + cx0) * 4..(y * img.width + cx0 + cw) * 4]);
        }
        let crop = PageImage { width: cw, height: ch, rgba };
        let text = self.words(page);
        let centre = |r: &Rect| ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
        let inside = |p: (f32, f32), r: &Rect| p.0 >= r.x0 - 1.0 && p.0 <= r.x1 + 1.0 && p.1 >= r.y0 - 1.0 && p.1 <= r.y1 + 1.0;
        ocr::joined(ocr::read(&crop).unwrap_or_default())
            .into_iter()
            .map(|w| {
                // a value after "=" read as the letter O ("CADJ=O" for "CADJ = 0" on the LM317's ripple graph)
                let mut t = ocr::fix_word(&w.text);
                if t.ends_with("=O") || t.ends_with("=o") {
                    t.pop();
                    t.push('0');
                }
                Word::plain(&t, Rect { x0: area.x0 + w.x0 / k, y0: area.y0 + w.y0 / k, x1: area.x0 + w.x1 / k, y1: area.y0 + w.y1 / k })
            })
            // the page's own text read again: keep the text's
            .filter(|w| !text.iter().any(|t| inside(centre(&w.rect), &t.rect) || inside(centre(&t.rect), &w.rect)))
            .collect()
    }

    /// The page's words and, after them, the ones it draws inside `area` (`drawn_words_in`).
    pub fn words_with_drawn(&self, page: usize, area: Rect) -> Vec<Word> {
        let mut all = self.words(page).to_vec();
        all.extend(self.drawn_words_in(page, area));
        all
    }

    /// The same at 4 pixels a point whatever the area's size, in pieces of at most 600 points (small numbers by a drawing).
    pub fn words_with_drawn_at(&self, page: usize, area: Rect) -> Vec<Word> {
        let mut all = self.words(page).to_vec();
        let (mut y, step) = (area.y0, 600.0f32);
        while y < area.y1 {
            let mut x = area.x0;
            while x < area.x1 {
                all.extend(self.drawn_words_at(page, Rect { x0: x, y0: y, x1: (x + step).min(area.x1), y1: (y + step).min(area.y1) }, 4.0));
                x += step;
            }
            y += step;
        }
        all
    }

    /// Where `query` is on a page.
    pub fn search_page(&self, page: usize, query: &Query) -> Vec<Hit> {
        text::search(page, self.words(page), query)
    }

    /// Where any of the queries is on a page, in reading order (top to bottom, left to right).
    pub fn search_page_any(&self, page: usize, queries: &[Query]) -> Vec<Hit> {
        let mut hits: Vec<Hit> = queries.iter().flat_map(|q| self.search_page(page, q)).collect();
        hits.sort_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0).then(a.rect.x0.total_cmp(&b.rect.x0)));
        hits.dedup_by(|b, a| a.rect == b.rect);
        // a shorter way of writing found inside a longer one ("Maximum Ratings" in "Absolute Maximum Ratings") is the same heading
        let inside = |a: &Rect, b: &Rect| a != b && a.x0 >= b.x0 - 0.5 && a.x1 <= b.x1 + 0.5 && a.y0 >= b.y0 - 0.5 && a.y1 <= b.y1 + 0.5;
        let all = hits.clone();
        hits.retain(|h| !all.iter().any(|o| inside(&h.rect, &o.rect)));
        hits
    }

    /// The words of a page inside a rectangle, as a table (for the pin table of a part).
    pub fn table_in(&self, page: usize, area: Rect) -> Table {
        read_table(self.words(page), area)
    }

    /// The numbers of a page that can be lengths (in millimetres, or as inches when no unit is written).
    pub fn lengths_on(&self, page: usize) -> Vec<PageLength> {
        dimensions::lengths(self.words(page))
    }

    /// The lengths printed inside a rectangle of a page (a package drawing cut out: its dimensions' numbers and where they stand).
    pub fn lengths_in(&self, page: usize, area: Rect) -> Vec<DrawnLength> {
        dimensions::lengths_in(self.words(page), area)
    }

    /// The pages that have a drawing of the land pattern or of the package (not the table of contents).
    pub fn dimension_pages(&self) -> Vec<usize> {
        let queries: Vec<Query> = [Heading::LandPattern, Heading::Package].into_iter().flat_map(Heading::queries).collect();
        (0..self.pages).filter(|&p| self.search_page_any(p, &queries).iter().any(|h| !h.in_contents)).collect()
    }

    /// The unit written right after a word on its line ("mm" after "0.65"), if there is one.
    /// The rows of `symbol` in the electrical characteristics tables of every page (`spec_table::find`), or, with none, the lines
    /// of that parameter's name under a shared symbol (`spec_table::find_by_name`).
    pub fn spec_values(&self, symbol: &str) -> Vec<spec_table::SpecValue> {
        let found: Vec<spec_table::SpecValue> = (0..self.page_count()).flat_map(|p| spec_table::find(p, self.words(p), symbol)).collect();
        if !found.is_empty() {
            return found;
        }
        // no row of that symbol anywhere: lines named so under a shared symbol
        (0..self.page_count()).flat_map(|p| spec_table::find_by_name(p, self.words(p), symbol)).collect()
    }

    /// The grade of the part number `part` among those the tables print over their groups of min / typ / max columns (onsemi's
    /// MC7800: "MC7805C" of "MC7805CTG"; the longest that `part` starts with), if the data sheet has such tables.
    pub fn grade_of(&self, part: &str) -> Option<String> {
        spec_table::grade_of(&self.grades(), part)
    }

    /// Every part number (grade) the tables print over their groups of min / typ / max columns, each once.
    pub fn grades(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for g in (0..self.page_count()).flat_map(|p| spec_table::grades(self.words(p))) {
            if !out.contains(&g) {
                out.push(g);
            }
        }
        out
    }

    /// `spec_values` for the part number `part`: where the tables print the grades over their columns and `part` is of one of
    /// them, only that grade's columns and tables (`spec_table::find_for`); otherwise as `spec_values`.
    pub fn spec_values_for(&self, symbol: &str, part: &str) -> Vec<spec_table::SpecValue> {
        // one table per part number, each under its own heading (TI's LM393 family: "電気的特性 LM393B" on page 6,
        // "LM2903B のスイッチング特性" on page 7): the rows of those pages
        let pages = self.part_table_pages(part);
        if !pages.is_empty() {
            let own: Vec<spec_table::SpecValue> = self.spec_values(symbol).into_iter().filter(|v| pages.contains(&v.page)).collect();
            if !own.is_empty() {
                return own;
            }
        }
        if self.grade_of(part).is_none() {
            return self.spec_values(symbol);
        }
        let found: Vec<spec_table::SpecValue> = (0..self.page_count()).flat_map(|p| spec_table::find_for(p, self.words(p), symbol, Some(part))).collect();
        if !found.is_empty() {
            return found;
        }
        (0..self.page_count()).flat_map(|p| spec_table::find_by_name_for(p, self.words(p), symbol, Some(part))).collect()
    }

    /// The pages whose table heading ("Electrical Characteristics", "Switching Characteristics", 電気的特性, スイッチング特性)
    /// names `part` as a word of its own ("LM393" in "LM193、LM293、LM393 の電気的特性", not in "LM393B"). From 0.
    pub fn part_table_pages(&self, part: &str) -> Vec<usize> {
        let part = part.trim();
        if part.is_empty() {
            return vec![];
        }
        let mut out = vec![];
        for p in 0..self.page_count() {
            let mut ws: Vec<&Word> = self.words(p).iter().collect();
            ws.sort_by(|a, b| (a.rect.y0 + a.rect.y1).total_cmp(&(b.rect.y0 + b.rect.y1)));
            let mut line: Vec<&Word> = vec![];
            let mut found = false;
            let check = |line: &[&Word]| {
                let text: String = line.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
                let low = text.to_lowercase();
                let heading = ["電気的特性", "スイッチング特性", "electrical characteristics", "switching characteristics"].iter().any(|h| low.contains(h));
                heading && text.split(|c: char| c.is_whitespace() || ",、，()（）:：「」".contains(c)).any(|t| t.eq_ignore_ascii_case(part))
            };
            for w in ws {
                let y = (w.rect.y0 + w.rect.y1) / 2.0;
                if line.last().is_some_and(|l| ((l.rect.y0 + l.rect.y1) / 2.0 - y).abs() > 3.0) {
                    found |= check(&line);
                    line.clear();
                }
                line.push(w);
            }
            found |= check(&line);
            if found {
                out.push(p);
            }
        }
        out
    }

    /// The conditions the table's rows give for the quantity a graph of `curve` shows (the PSRR's "IL = 500mA", the
    /// dropout's "IOUT = 250mA"), for picking the graph's curve of the same condition (`pick::pick_with`). The axis's own
    /// quantity (frequency, the load current of a dropout graph) and the temperature are left out.
    pub fn curve_conditions(&self, curve: figures::Curve) -> Vec<(String, f64)> {
        use figures::Curve;
        let (symbols, skip): (&[&str], &[&str]) = match curve {
            Curve::Ripple => (&["PSRR", "RR", "SVR", "Ripple"], &["f", "freq", "frequency", "fripple", "vripple"]),
            Curve::NoiseDensity => (&["eN", "en", "Vn", "Noise"], &["f", "freq", "frequency", "bw"]),
            Curve::Dropout => (&["VDO", "VDROP", "Vdropout", "VD"], &["il", "io", "iout", "iload", "ic"]),
            _ => return vec![],
        };
        let skip = |n: &str| {
            let n = normalize(n);
            skip.contains(&n.as_str()) || matches!(n.as_str(), "ta" | "tj" | "tc" | "t")
        };
        let mut out: Vec<(String, f64)> = vec![];
        for s in symbols {
            for v in self.spec_values(s) {
                for (n, x) in spec_table::conditions_in(&v.conditions) {
                    if !skip(&n) && !out.iter().any(|o| o.0 == n && o.1 == x) {
                        out.push((n, x));
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
        // no row read (a table without a symbol column, LTC's LT3045): the lines naming the quantity with conditions
        // ("Ripple Rejection VRIPPLE = 500mVP-P, fRIPPLE = 120Hz, ILOAD = 500mA, COUT = 10µF")
        let phrases: &[&str] = match curve {
            Curve::Ripple => &["ripple rejection", "psrr"],
            Curve::NoiseDensity => &["noise spectral", "noise density"],
            Curve::Dropout => &["dropout voltage"],
            _ => &[],
        };
        for p in 0..self.page_count() {
            for line in figures::lines(self.words(p)) {
                let mut l = line.clone();
                l.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
                let text = l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
                let low = normalize(&text);
                if !text.contains('=') || !phrases.iter().any(|ph| low.contains(ph)) {
                    continue;
                }
                for (n, x) in spec_table::conditions_in(&text) {
                    if !skip(&n) && !out.iter().any(|o| o.0 == n && o.1 == x) {
                        out.push((n, x));
                    }
                }
            }
            if !out.is_empty() {
                break;
            }
        }
        out
    }

    pub fn unit_after(&self, page: usize, word: &Word) -> Option<String> {
        text::unit_after(self.words(page), word)
    }

    /// Part numbers the first page may be about, the likeliest first (for a person to pick from).
    pub fn name_candidates(&self) -> Vec<String> {
        let first = suggest::name_candidates(self.words(0));
        // a first page that names no part (onsemi's notice before a Fairchild sheet: "… Is Now Part of ON Semiconductor"):
        // the next page's (PN2222A)
        if first.is_empty() && self.pages > 1 { suggest::name_candidates(self.words(1)) } else { first }
    }

    /// The graph captions of every page and the curve each graph shows (`figures::figures`).
    pub fn figures(&self) -> Vec<figures::Figure> {
        let mut all: Vec<figures::Figure> = (0..self.pages).flat_map(|p| figures::figures(p, self.words(p))).collect();
        figures::place_graphs(&mut all);
        // the graphs with a title and no numbered caption (Linear Technology, AMS), after the vote: their graphs are below
        let titled: Vec<figures::Figure> = (0..self.pages).flat_map(|p| figures::titled(p, self.words(p), &all)).collect();
        all.extend(titled);
        all.sort_by_key(|f| f.page);
        all
    }

    /// The values of a measuring condition printed in a figure's graph or under its caption ("VCE = 10 V" of an hFE
    /// graph), each once, in SI units as magnitudes (`figures::conditions`).
    pub fn figure_condition(&self, f: &figures::Figure, name: &str) -> Vec<f64> {
        figures::conditions(self.words(f.page), f, name)
    }

    /// The capacitors the data sheet names with a value ("CIN = 1µF": `companions::read`), each with its most written value.
    pub fn capacitors(&self) -> Vec<companions::FoundCap> {
        let pages: Vec<&[Word]> = (0..self.pages).map(|p| self.words(p)).collect();
        companions::read(&pages)
    }

    /// The ESR the data sheet asks of the capacitors beside the part (`companions::esr`).
    pub fn esr(&self) -> Option<companions::FoundEsr> {
        let pages: Vec<&[Word]> = (0..self.pages).map(|p| self.words(p)).collect();
        companions::esr(&pages)
    }

    /// The part numbers of `name`'s family the data sheet names (its ordering information), each with its first page
    /// (`ordering::part_numbers`).
    pub fn part_numbers(&self, name: &str) -> Vec<(String, usize)> {
        let pages: Vec<&[Word]> = (0..self.pages).map(|p| self.words(p)).collect();
        ordering::part_numbers(&pages, &ordering::family(name))
    }

    /// The package of each part number of the family of `name`, from its ordering table's line (`ordering::part_packages`).
    pub fn part_packages(&self, name: &str) -> Vec<(String, String)> {
        let pages: Vec<&[Word]> = (0..self.pages).map(|p| self.words(p)).collect();
        ordering::part_packages(&pages, &ordering::family(name))
    }

    /// The temperature range of each part number of the family of `name`, from its ordering table's line
    /// (`ordering::part_temperatures`).
    pub fn part_temperatures(&self, name: &str) -> Vec<(String, (f64, f64))> {
        let pages: Vec<&[Word]> = (0..self.page_count()).map(|p| self.words(p)).collect();
        ordering::part_temperatures(&pages, &ordering::family(name))
    }

    /// The output voltages the data sheet lists as options (`ordering::voltage_options`).
    pub fn voltage_options(&self) -> Vec<f64> {
        let pages: Vec<&[Word]> = (0..self.pages).map(|p| self.words(p)).collect();
        ordering::voltage_options(&pages)
    }

    /// The lineup tables (one row per part number) of every page (`lineup::lineups`).
    pub fn lineups(&self) -> Vec<lineup::Lineup> {
        let owned: Vec<Vec<Word>> = (0..self.pages).map(|p| self.table_words(p)).collect();
        let pages: Vec<&[Word]> = owned.iter().map(|w| w.as_slice()).collect();
        lineup::lineups(&pages)
    }

    /// The power inductors of the lineup tables (`lineup::inductor`).
    pub fn inductor_rows(&self) -> Vec<lineup::InductorRow> {
        lineup::inductor(&self.lineups())
    }

    /// The aluminium electrolytic capacitors of the lineup tables (`lineup::electrolytic`).
    pub fn electrolytic_rows(&self) -> Vec<lineup::ElcapRow> {
        lineup::electrolytic(&self.lineups())
    }

    /// The zener diodes of the lineup tables (`lineup::zener`).
    pub fn zener_rows(&self) -> Vec<lineup::ZenerRow> {
        lineup::zener(&self.lineups())
    }

    /// The thermal resistances of every page (`thermal::read`): the thermal table's rows and the power deratings.
    pub fn thermal(&self) -> Vec<thermal::ThermalRow> {
        (0..self.pages).flat_map(|p| thermal::read(p, self.words(p))).collect()
    }

    /// A Darlington's two resistors (R1, R2 in ohms) from the circuit drawing, and the page (`figures::darlington_resistors`).
    pub fn darlington_resistors(&self) -> Option<(f64, f64, usize)> {
        (0..self.pages).find_map(|p| figures::darlington_resistors(self.words(p)).map(|(a, b)| (a, b, p)))
    }

    /// The plots of a page found by their frames (`plot_read::page_frames`), for graphs without a "Figure N." caption, each with its
    /// frame: those with numbers on both axes or a grid of six lines each way (a table or a box of text has neither), the inner one of
    /// two (a page's border).
    pub fn page_plots(&self, page: usize) -> Vec<(figures::Figure, Rect)> {
        let Some((pw, ph)) = self.page_size(page) else { return vec![] };
        let Ok(img) = self.render(page, 4.0) else { return vec![] };
        let k = img.width as f32 / pw;
        let whole = Rect { x0: 0.0, y0: 0.0, x1: pw, y1: ph };
        let plots: Vec<(figures::Figure, Rect)> = plot_read::page_frames(&img, k, whole)
            .into_iter()
            .map(|r| (figures::Figure::of_frame(page, r, self.words(page)), r))
            .filter(|(f, r)| {
                axes::read(self.words(page), f.area, f.rect).is_some_and(|a| a.x.axis().problem().is_none() && a.y.axis().problem().is_none())
                    || (plot_read::frame_lines(&img, k, *r, true).len() >= 6 && plot_read::frame_lines(&img, k, *r, false).len() >= 6)
            })
            .collect();
        let holds = |o: &Rect, r: &Rect| o.x0 <= r.x0 + 2.0 && o.x1 >= r.x1 - 2.0 && o.y0 <= r.y0 + 2.0 && o.y1 >= r.y1 - 2.0;
        let inner: Vec<bool> = plots.iter().map(|(_, r)| !plots.iter().any(|(_, s)| s != r && holds(r, s))).collect();
        plots.into_iter().zip(inner).filter(|(_, i)| *i).map(|(p, _)| p).collect()
    }

    /// The figure with its whole plot in its area, when the plot is taller than a caption's area reaches (`plot_read::uncut_area`).
    pub fn whole_figure(&self, f: &figures::Figure) -> figures::Figure {
        self.figure_frame(f).0
    }

    /// [`whole_figure`](Self::whole_figure) with its plot's frame, when one is found.
    fn figure_frame(&self, f: &figures::Figure) -> (figures::Figure, Option<Rect>) {
        let mut whole = f.clone();
        let (Ok(img), Some((pw, _))) = (self.render(f.page, 4.0), self.page_size(f.page)) else { return (whole, None) };
        let k = img.width as f32 / pw;
        if let Some(area) = plot_read::uncut_area(&img, k, f.area) {
            whole.area = area;
        }
        let frame = plot_read::plot_frame(&img, k, whole.area);
        (whole, frame)
    }

    /// The axes of a figure's graph read from its tick labels (`axes::read`).
    /// When the tick labels are drawn as lines rather than letters, they are read off the drawn graph by the OCR
    /// (`ocr`, Windows only), and the axis titles turned up the page off the picture turned a quarter.
    pub fn figure_axes(&self, f: &figures::Figure) -> Option<axes::ReadAxes> {
        let (f, frame) = self.figure_frame(f);
        let words = self.words(f.page);
        let read = axes::read(words, f.area, f.rect);
        // the numbers of the graph beside it (its labels nearer the caption's middle): those around this plot's own frame instead
        if let (Some(r), Some(a)) = (frame, &read)
            && !a.around(r)
        {
            let own = figures::Figure::of_frame(f.page, r, words);
            let near: Vec<Word> = words.iter().filter(|w| w.rect.x0 > r.x0 - 75.0 && w.rect.x1 < r.x1 + 16.0 && w.rect.y0 > r.y0 - 12.0 && w.rect.y1 < r.y1 + 50.0).cloned().collect();
            match axes::read(&near, own.area, own.rect).filter(|b| b.around(r)) {
                Some(b) => return Some(b),
                // none rather than the axes of a graph that lies beside this one altogether, each with a frame of its own (not a legend's
                // box or a part of a grid taken for the frame)
                None if a.beside(r) => {
                    let plots = self.page_plots(f.page);
                    let same = |o: &Rect| (o.x0 - r.x0).abs() < 4.0 && (o.x1 - r.x1).abs() < 4.0 && (o.y0 - r.y0).abs() < 4.0 && (o.y1 - r.y1).abs() < 4.0;
                    if plots.iter().any(|(_, o)| a.around(*o)) && plots.iter().any(|(_, o)| same(o)) {
                        return None;
                    }
                }
                None => {}
            }
        }
        read.or_else(|| self.figure_axes_by_ocr(&f))
    }

    /// A figure's axes as read off its tick labels, each tick moved onto its line of the grid (`plot_read::snap_ticks`), and how far
    /// the farthest moved (points): the labels of a redrawn graph stand beside their lines (onsemi's up to 0.13 of a decade: 35 % of a
    /// current). An axis whose grid is not found, or does not agree with its labels, stays as it is.
    pub fn axes_on_grid(&self, f: &figures::Figure, mut a: axes::ReadAxes) -> (axes::ReadAxes, f32) {
        let Some((pw, _)) = self.page_size(f.page) else { return (a, 0.0) };
        let Ok(img) = self.render(f.page, 4.0) else { return (a, 0.0) };
        let k = img.width as f32 / pw;
        let area = plot_read::uncut_area(&img, k, f.area).unwrap_or(f.area);
        let Some(frame) = plot_read::plot_frame(&img, k, area) else { return (a, 0.0) };
        let mut moved = 0.0f32;
        for (axis, across) in [(&mut a.x, true), (&mut a.y, false)] {
            if !across {
                axis.add_split_labels(self.words(f.page), frame);
            }
            let labels: Vec<(f64, f32)> = axis.ticks.iter().filter_map(|(at, t)| graph::tick_value(t).map(|v| (v, *at))).collect();
            let lines = plot_read::frame_lines(&img, k, frame, across);
            let on = plot_read::snap_ticks(&labels, &lines, axis.log);
            // a log axis whose lines are not where a logarithm has them: each value at its own line
            let near: Vec<graph::Tick> = on.clone().unwrap_or_else(|_| labels.iter().map(|&(value, at)| graph::Tick { at, value }).collect());
            // (with every label along this frame: not on a box inside the plot taken for it)
            let (lo, hi) = if across { (frame.x0, frame.x1) } else { (frame.y0, frame.y1) };
            let along = labels.iter().all(|l| l.1 > lo - 8.0 && l.1 < hi + 8.0);
            if axis.log && along && let Some(drawn) = plot_read::uneven_lines(&near, &lines, across) {
                axis.ticks = drawn.iter().map(|t| (t.at, format!("{}", (t.value * 1e9).round() / 1e9))).collect();
                moved = moved.max(plot_read::unevenness(&drawn));
                continue;
            }
            let Ok(on) = on else { continue };
            // the labels as printed, at their lines; one on no line found (the frame's, a line a label box hides) where the others put it
            let scale = graph::Axis { log: axis.log, ticks: on.clone() };
            let ticks: Vec<(f32, String)> = axis
                .ticks
                .iter()
                .filter_map(|(at, t)| {
                    let v = graph::tick_value(t)?;
                    let to = on.iter().find(|k| k.value == v).map(|k| k.at).or_else(|| scale.position(v))?;
                    moved = moved.max((to - at).abs());
                    Some((to, t.clone()))
                })
                .collect();
            axis.ticks = ticks;
        }
        (a, moved)
    }

    fn figure_axes_by_ocr(&self, f: &figures::Figure) -> Option<axes::ReadAxes> {
        // the OCR reads small digits differently at different sizes and in black and white: 4 pixels per point
        // (6-point labels 24 pixels high), 6, 6 in black and white (grey 200 and darker is black), 3, 3 in black and white
        [(4.0, None), (6.0, None), (6.0, Some(200)), (3.0, None), (3.0, Some(200))].into_iter().find_map(|(px, bw)| self.figure_axes_by_ocr_at(f, px, bw))
    }

    fn figure_axes_by_ocr_at(&self, f: &figures::Figure, px_per_pt: f32, bw: Option<u32>) -> Option<axes::ReadAxes> {
        let (pw, ph) = self.page_size(f.page)?;
        // the same area axes::read looks in, on the page
        let area = Rect { x0: (f.area.x0 - 140.0).max(0.0), y0: (f.area.y0 - 20.0).max(0.0), x1: (f.area.x1 + 140.0).min(pw), y1: (f.area.y1 + 20.0).min(ph) };
        // less when the area would be too big for the OCR
        let k = (2500.0 / (area.x1 - area.x0).max(area.y1 - area.y0)).min(px_per_pt);
        let page = self.render(f.page, k).ok()?;
        let k = page.width as f32 / pw;
        let (cx0, cy0) = ((area.x0 * k) as usize, (area.y0 * k) as usize);
        let (cw, ch) = (((area.x1 - area.x0) * k) as usize, ((area.y1 - area.y0) * k) as usize);
        let (cw, ch) = (cw.min(page.width - cx0), ch.min(page.height - cy0));
        let mut rgba = Vec::with_capacity(cw * ch * 4);
        for y in cy0..cy0 + ch {
            rgba.extend_from_slice(&page.rgba[(y * page.width + cx0) * 4..(y * page.width + cx0 + cw) * 4]);
        }
        let crop = PageImage { width: cw, height: ch, rgba };
        let crop = match bw {
            Some(grey) => ocr::black_and_white(&crop, grey),
            None => crop,
        };
        let to_page = |x: f32, y: f32| (area.x0 + x / k, area.y0 + y / k);
        let words: Vec<Word> = ocr::joined(ocr::read(&crop)?)
            .into_iter()
            .map(|w| {
                let ((x0, y0), (x1, y1)) = (to_page(w.x0, w.y0), to_page(w.x1, w.y1));
                Word::plain(&w.text, Rect { x0, y0, x1, y1 })
            })
            .collect();
        let mut axes = axes::read_ocr(&words, f.area, f.rect)?;
        // the vertical axis's title is printed up the page: read it off the picture turned a quarter clockwise (a pixel
        // (x, y) of it is (y, height - 1 - x) of the crop), left of the plot
        if axes.y.prefix == 1.0 {
            let left = axes.x.ticks.iter().map(|t| t.0).fold(f32::MAX, f32::min);
            let titles: Vec<Word> = ocr::read(&ocr::turned(&crop))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|w| {
                    let ((x0, y0), (x1, y1)) = (to_page(w.y0, ch as f32 - w.x1), to_page(w.y1, ch as f32 - w.x0));
                    (x1 < left).then(|| Word::plain(&w.text, Rect { x0, y0, x1, y1 }))
                })
                .collect();
            if let Some(k) = axes::unit_prefix(&titles.iter().collect::<Vec<_>>()) {
                axes.y.prefix = k;
            }
        }
        Some(axes)
    }

    /// The transistor is a P type (PNP, P-channel) by what the first pages say; None when they say neither.
    pub fn p_type(&self) -> Option<bool> {
        let first: Vec<&[Word]> = (0..self.pages.min(2)).map(|p| self.words(p)).collect();
        suggest::p_type(&first)
    }

    /// The kind of part the first pages talk about most, as a category name of the part list.
    pub fn category_hint(&self) -> Option<&'static str> {
        let first: Vec<&[Word]> = (0..self.pages.min(2)).map(|p| self.words(p)).collect();
        suggest::category_hint(&first)
    }

    /// Draws a page. `scale` is pixels per point; it is lowered when the picture would exceed `MAX_SIDE_PX`.
    pub fn render(&self, page: usize, scale: f32) -> Result<PageImage, String> {
        let pages = self.pdf.pages();
        let Some(p) = pages.get(page) else { return Err(format!("{} ページ目はありません", page + 1)) };
        let (w, h) = p.render_dimensions();
        if !(w > 0.0 && h > 0.0) {
            return Err("ページの大きさが分かりません".into());
        }
        let scale = scale.clamp(0.05, MAX_SIDE_PX / w.max(h));
        let drawn = catch_unwind(AssertUnwindSafe(|| {
            let cache = RenderCache::new();
            render(
                p,
                &cache,
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
            )
        }))
        .map_err(|_| "このページを描いている途中で失敗しました".to_string())?;
        // the background is opaque, so premultiplied and straight alpha are the same bytes
        Ok(PageImage { width: drawn.width() as usize, height: drawn.height() as usize, rgba: drawn.data_as_u8_slice().to_vec() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF (A6 landscape-ish, 200 x 100 pt) with a black box on a white page, written by hand.
    fn tiny_pdf() -> Vec<u8> {
        pdf_with("0 g 20 20 60 40 re f", "<< >>")
    }

    /// The same one-page PDF with other content and resources.
    fn pdf_with(content: &str, resources: &str) -> Vec<u8> {
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources {resources} >>"),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = vec![];
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        offsets.push(out.len());
        out += &format!("4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n", content.len());
        let xref = out.len();
        out += &format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
        for o in &offsets {
            out += &format!("{o:010} 00000 n \n");
        }
        out += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1);
        out.into_bytes()
    }

    #[test]
    fn opens_and_draws_a_page() {
        let d = Datasheet::open(tiny_pdf()).unwrap();
        assert_eq!(d.page_count(), 1);
        assert_eq!(d.page_size(0), Some((200.0, 100.0)));
        let img = d.render(0, 2.0).unwrap();
        assert_eq!((img.width, img.height), (400, 200));
        assert_eq!(img.rgba.len(), 400 * 200 * 4);
        let px = |x: usize, y: usize| &img.rgba[(y * img.width + x) * 4..][..4];
        // the box spans x 20..80, y (from the top) 20..60 points: inside is black, outside is white
        assert_eq!(px(100, 80), &[0, 0, 0, 255]);
        assert_eq!(px(300, 150), &[255, 255, 255, 255]);
    }

    const HELVETICA: &str = "<< /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>";

    /// Text drawn with a standard font that is not embedded: "Pin 1 SOIC-8" on one line, "GND" below.
    fn text_pdf() -> Vec<u8> {
        pdf_with("BT /F1 10 Tf 20 70 Td (Pin 1 SOIC-8) Tj 0 -20 Td (GND) Tj ET", HELVETICA)
    }

    #[test]
    fn reads_words_with_places() {
        let d = Datasheet::open(text_pdf()).unwrap();
        let words = d.words(0);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["Pin", "1", "SOIC-8", "GND"]);
        // the first line's baseline is 70 pt up from the bottom of a 100 pt page, so 30 pt from the top
        let pin = words[0].rect;
        assert!((pin.x0 - 20.0).abs() < 0.5, "{pin:?}");
        assert!(pin.y0 < 30.0 && pin.y1 > 30.0, "{pin:?}");
        // "Pin" in Helvetica 10 pt is 6.67 + 2.22 + 5.56 = 14.45 pt wide
        assert!((pin.x1 - pin.x0 - 14.45).abs() < 0.1, "{pin:?}");
        // the second line is 20 pt lower
        assert!(words[3].rect.y0 > words[2].rect.y0 + 15.0);
        assert!(d.words(7).is_empty());
        assert!(Datasheet::open(tiny_pdf()).unwrap().words(0).is_empty());
    }

    #[test]
    fn finds_words_and_phrases() {
        let d = Datasheet::open(text_pdf()).unwrap();
        // a part of a word, and any case
        let h = d.search_page(0, &Query::new("soic").unwrap());
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text, "SOIC-8");
        assert_eq!(h[0].context, "Pin 1 SOIC-8");
        assert_eq!(h[0].rect, d.words(0)[2].rect);
        // words one after the other join into one box
        let h = d.search_page(0, &Query::new("pin 1").unwrap());
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text, "Pin 1");
        assert!(h[0].rect.x1 > d.words(0)[1].rect.x0);
        // the order matters
        assert!(d.search_page(0, &Query::new("1 pin").unwrap()).is_empty());
        assert!(d.search_page(0, &Query::new("zzz").unwrap()).is_empty());
        assert!(Query::new("   ").is_none());
    }

    /// A title in big letters, then smaller lines: values, a package, the headings.
    fn title_pdf() -> Vec<u8> {
        pdf_with(
            "BT /F1 16 Tf 10 82 Td (LM393B, LM2903B) Tj 0 -20 Td (Dual Comparator) Tj /F1 8 Tf 0 -16 Td (30V 5.7A SOT-23 LM393B LM393B) Tj 0 -12 Td (Absolute Maximum Ratings) Tj ET",
            HELVETICA,
        )
    }

    #[test]
    fn suggests_names_and_kind_and_finds_headings() {
        let d = Datasheet::open(title_pdf()).unwrap();
        assert_eq!(d.name_candidates(), ["LM393B", "LM2903B"]);
        assert_eq!(d.category_hint(), Some("コンパレータ"));
        let h = d.search_page_any(0, &Heading::AbsMax.queries());
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text, "Absolute Maximum Ratings");
        assert!(d.search_page_any(0, &Heading::LandPattern.queries()).is_empty());
        // the Japanese words are in every heading's list, for the Japanese data sheets
        assert!(HEADINGS.iter().all(|h| h.terms().iter().any(|t| !t.is_ascii())));
        assert!(Datasheet::open(text_pdf()).unwrap().category_hint().is_none());
    }

    #[test]
    fn a_row_of_the_table_of_contents_is_told_from_the_heading() {
        let d = Datasheet::open(pdf_with(
            "BT /F1 8 Tf 10 80 Td (Pin Configuration ............................ 4) Tj 0 -30 Td (Pin Configuration) Tj ET",
            HELVETICA,
        ))
        .unwrap();
        let h = d.search_page_any(0, &Heading::PinConfig.queries());
        assert_eq!(h.len(), 2);
        // top to bottom: the contents row first
        assert!(h[0].in_contents && h[0].context.contains("...."));
        assert!(!h[1].in_contents);
    }

    #[test]
    fn the_unit_after_a_number_is_found_on_its_line_only() {
        let d = Datasheet::open(pdf_with("BT /F1 10 Tf 10 70 Td (0.65 mm 1.27 BSC) Tj 0 -20 Td (3.9) Tj 40 0 Td (mm) Tj ET", HELVETICA)).unwrap();
        let w = d.words(0);
        let texts: Vec<&str> = w.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["0.65", "mm", "1.27", "BSC", "3.9", "mm"]);
        assert_eq!(d.unit_after(0, &w[0]).as_deref(), Some("mm"));
        // "BSC" is not a unit; a unit on the next line, or far away, does not count
        assert_eq!(d.unit_after(0, &w[2]), None);
        assert_eq!(d.unit_after(0, &w[4]), None);
    }

    #[test]
    fn a_caption_across_the_columns_does_not_join_them() {
        // the caption lies over the two number columns; the body rows are name | number | number | text
        let cell = |x: u32, y: u32, t: &str| format!("BT /F1 6 Tf {x} {y} Td ({t}) Tj ET ");
        let mut content = cell(55, 90, "Table 4-1. Pin Functions");
        for (y, row) in [(75, ["VIN", "1", "9", "Input"]), (65, ["GND", "2", "8", "Ground"]), (55, ["OUT", "3", "7", "Output"])] {
            for (x, t) in [10, 60, 100, 140].into_iter().zip(row) {
                content += &cell(x, y, t);
            }
        }
        let d = Datasheet::open(pdf_with(&content, HELVETICA)).unwrap();
        let t = d.table_in(0, Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 100.0 });
        assert_eq!(t.columns, 4, "{t:?}");
        assert_eq!(guess_columns(&t), Some((1, 0)));
        assert_eq!(pin_lines(&pins_from(&t, 1, 0)), "1 VIN\n2 GND\n3 OUT");
    }

    #[test]
    fn lengths_of_a_land_pattern_page_are_read_with_their_units() {
        let content = "BT /F1 8 Tf 10 85 Td (Recommended Land Pattern) Tj 0 -14 Td (1.27) Tj 30 0 Td (0.60 mm) Tj -30 -14 Td (0.050) Tj 30 0 Td (5.7 A) Tj 40 0 Td (4.0-5.0) Tj ET";
        let d = Datasheet::open(pdf_with(content, HELVETICA)).unwrap();
        assert_eq!(d.dimension_pages(), [0]);
        let l = d.lengths_on(0);
        // 1.27 is itself, or inches; 0.60 mm is mm; 0.050 may be inches; 5.7 A is not a length; a range gives both ends
        assert!(find_length(&l, 1.27).is_some());
        assert!(find_length(&l, 0.6).is_some());
        assert!(find_length(&l, 0.050 * 25.4).is_some());
        assert!(find_length(&l, 5.7).is_none());
        assert!(find_length(&l, 4.0).is_some() && find_length(&l, 5.0).is_some());
        // a page without such a heading is not a land pattern page
        assert!(Datasheet::open(text_pdf()).unwrap().dimension_pages().is_empty());
    }

    #[test]
    fn picks_the_name_under_a_place_in_a_run_of_names() {
        let d = Datasheet::open(pdf_with("BT /F1 10 Tf 20 70 Td (LM393B,LM2903B,LM193) Tj ET", HELVETICA)).unwrap();
        let w = &d.words(0)[0];
        assert_eq!(w.text, "LM393B,LM2903B,LM193");
        assert_eq!(w.tokens().collect::<Vec<_>>(), ["LM393B", "LM2903B", "LM193"]);
        let at = |i: usize| w.token_at(w.rect.x0 + (w.rect.x1 - w.rect.x0) * (i as f32 + 0.5) / w.text.chars().count() as f32);
        assert_eq!(at(2), Some("LM393B"));
        assert_eq!(at(9), Some("LM2903B"));
        assert_eq!(at(18), Some("LM193"));
        assert_eq!(at(6), None); // on the comma
    }

    #[test]
    fn normalizes_for_search() {
        assert_eq!(normalize("\u{FF30}\u{FF49}\u{FF4E}"), "pin");
        assert_eq!(normalize("\u{FB01}ne"), "fine");
        assert_eq!(normalize("V\u{2212}1\u{2013}2"), "v-1-2");
    }

    #[test]
    fn big_scale_is_limited() {
        let d = Datasheet::open(tiny_pdf()).unwrap();
        let img = d.render(0, 1000.0).unwrap();
        assert!(img.width as f32 <= MAX_SIDE_PX && img.height as f32 <= MAX_SIDE_PX);
    }

    #[test]
    fn bad_files_give_a_message() {
        assert!(Datasheet::open(b"not a pdf".to_vec()).err().unwrap().contains("PDF"));
        assert!(Datasheet::open(vec![]).is_err());
        assert!(Datasheet::open(tiny_pdf()).unwrap().render(5, 1.0).is_err());
    }
}
