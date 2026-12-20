//! The style sheet: a small CSS-like text (`assets/ui.css`), read into rules of selectors and declarations, and the rules that
//! apply to an element given the chain of its ancestors. GUI-free (only the colour type of egui), so the tests need no window.
//!
//! ```css
//! /* comments */
//! :root        { accent: #1a5a82; row-gap: 5; }      /* tokens: the whole screen (`theme.rs`) */
//! :root.light  { error: #be2d2d; }                   /* tokens on the light panels */
//! button.primary { fill: var(accent); rounding: 4; }
//! panel#schematic section > heading { color: #8cf; } /* `>` is read as a space: any depth */
//! a, b { … }                                         /* the same declarations for both */
//! ```
//!
//! A selector is a chain of compounds, the last one the element itself, the others its ancestors in order (at any depth). A compound is
//! a kind (`button`), a name (`#schematic`) and classes (`.primary`), any of them, or `*`. The more specific rule wins (names, then
//! classes, then kinds), and among equals the later one, as in CSS. Every declaration keeps where its value is in the text, so the
//! inspector can change it in place (`set_value`, `add_declaration`).

use eframe::egui::Color32;
use std::collections::HashMap;
use std::ops::Range;

/// One element of the chain: what a scope of the screen or a widget is (`dom.rs` makes these from the `Ui` stack).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct El {
    pub kind: String,
    pub name: Option<String>,
    pub classes: Vec<String>,
    /// An egui window's area (`window`): egui names it after the window's title, so `window#設定` matches the window titled 設定
    /// without a mark in the code (`window_id`).
    pub area: Option<eframe::egui::Id>,
    /// Marked by the code (`dom::scope`), not one of egui's own kinds: a marked scope has put its rules in its style already.
    pub marked: bool,
    /// What it is like now (`section:open`): `open` or `closed` for a fold, `disabled` for a scope that cannot be used.
    pub states: Vec<String>,
}

/// The id egui gives the area of a window with this title (`egui::Window::new`: `Id::new(title.text())`).
pub fn window_id(title: &str) -> eframe::egui::Id {
    eframe::egui::Id::new(Some(std::borrow::Cow::Borrowed(title)))
}

impl El {
    /// `kind#name.class1.class2`, any part left out (the form the code writes and the inspector shows).
    pub fn parse(s: &str) -> Self {
        let c = Compound::parse(s);
        Self { kind: c.kind.unwrap_or_default(), name: c.name, classes: c.classes, area: None, marked: false, states: c.states }
    }

    /// As a selector, with what it is like now: `section:open`.
    pub fn text(&self) -> String {
        let mut s = self.plain();
        for c in &self.states {
            s += &format!(":{c}");
        }
        s
    }

    /// As a selector without its state (what stays the same from frame to frame): `section`.
    pub fn plain(&self) -> String {
        let mut s = self.kind.clone();
        if let Some(n) = &self.name {
            s += &format!("#{n}");
        }
        for c in &self.classes {
            s += &format!(".{c}");
        }
        s
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compound {
    pub kind: Option<String>,
    pub name: Option<String>,
    pub classes: Vec<String>,
    /// `:root` (the tokens).
    pub root: bool,
    /// `:open`, `:closed`, `:disabled`: only while the element is so.
    pub states: Vec<String>,
}

impl Compound {
    fn parse(s: &str) -> Self {
        let mut c = Compound::default();
        let s = s.trim();
        let s = if let Some(rest) = s.strip_prefix(":root") {
            c.root = true;
            rest
        } else {
            s
        };
        // split before every '#' and '.': the first piece (if any) is the kind
        let mut piece = String::new();
        let mut mark = ' ';
        let flush = |mark: char, piece: &mut String, c: &mut Compound| {
            let p = std::mem::take(piece);
            if p.is_empty() {
                return;
            }
            match mark {
                '#' => c.name = Some(p),
                '.' => c.classes.push(p),
                ':' => c.states.push(p),
                _ if p != "*" => c.kind = Some(p),
                _ => {}
            }
        };
        for ch in s.chars() {
            if ch == '#' || ch == '.' || ch == ':' {
                flush(mark, &mut piece, &mut c);
                mark = ch;
            } else {
                piece.push(ch);
            }
        }
        flush(mark, &mut piece, &mut c);
        c
    }

    fn matches(&self, el: &El) -> bool {
        // a window by its title: as written in the sheet (Japanese) or as shown (the English screen)
        let named = |n: &String| el.name.as_ref() == Some(n) || el.area.is_some_and(|a| a == window_id(n) || a == window_id(&i18n::tr_dyn(n)));
        !self.root && self.kind.as_ref().is_none_or(|k| *k == el.kind) && self.name.as_ref().is_none_or(named) && self.classes.iter().all(|c| el.classes.contains(c)) && self.states.iter().all(|c| el.states.contains(c))
    }

    fn specificity(&self) -> (usize, usize, usize) {
        (usize::from(self.name.is_some()), self.classes.len() + self.states.len(), usize::from(self.kind.is_some()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    pub parts: Vec<Compound>,
    /// As written (one of a comma list).
    pub text: String,
}

impl Selector {
    pub fn parse(s: &str) -> Self {
        let text = s.split_whitespace().collect::<Vec<_>>().join(" ");
        Self { parts: text.split(|c: char| c.is_whitespace() || c == '>').filter(|p| !p.is_empty()).map(Compound::parse).collect(), text }
    }

    pub fn is_root(&self) -> bool {
        self.parts.len() == 1 && self.parts[0].root
    }

    /// Whether it applies to the last element of `chain` (the ones before it are its ancestors, the outermost first).
    pub fn matches(&self, chain: &[El]) -> bool {
        let Some((subject, ancestors)) = self.parts.split_last() else { return false };
        let Some((el, mut above)) = chain.split_last() else { return false };
        if !subject.matches(el) {
            return false;
        }
        // each ancestor compound, from the nearest, somewhere further out than the one before
        for part in ancestors.iter().rev() {
            match above.iter().rposition(|e| part.matches(e)) {
                Some(i) => above = &above[..i],
                None => return false,
            }
        }
        true
    }

    fn specificity(&self) -> (usize, usize, usize) {
        self.parts.iter().map(Compound::specificity).fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decl {
    pub prop: String,
    pub value: String,
    /// The line (from 1) and where the value is in the text.
    pub line: usize,
    pub span: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub selector: Selector,
    pub decls: Vec<Decl>,
    pub line: usize,
    /// Where its `}` is (a new declaration goes before it).
    pub close: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub text: String,
    pub rules: Vec<Rule>,
    /// What could not be read, with its line ("12 行目: …").
    pub errors: Vec<String>,
}

/// One property as it applies: the value, and the rule and declaration it comes from (for the inspector).
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub value: String,
    pub rule: usize,
    pub decl: usize,
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].matches('\n').count() + 1
}

impl Sheet {
    pub fn parse(text: &str) -> Self {
        // comments become spaces of the same length, so every place stays where it is in the text
        let mut clean: Vec<u8> = text.as_bytes().to_vec();
        let mut i = 0;
        while let Some(start) = text[i..].find("/*").map(|k| k + i) {
            let end = text[start + 2..].find("*/").map_or(text.len(), |k| start + 2 + k + 2);
            for b in &mut clean[start..end] {
                if *b != b'\n' {
                    *b = b' ';
                }
            }
            i = end;
            if i >= text.len() {
                break;
            }
        }
        // the bytes of a comment were all replaced by ASCII spaces, so this is still UTF-8 at the same places
        let clean = String::from_utf8(clean).unwrap_or_else(|_| text.to_string());
        let mut sheet = Sheet { text: text.to_string(), ..Default::default() };
        let mut at = 0;
        while let Some(open) = clean[at..].find('{').map(|k| k + at) {
            let sel_text = clean[at..open].trim();
            let Some(close) = clean[open..].find('}').map(|k| k + open) else {
                sheet.errors.push(format!("{} 行目: 「{{」に対応する「}}」がありません", line_of(text, open)));
                break;
            };
            if sel_text.is_empty() {
                sheet.errors.push(format!("{} 行目: 「{{」の前にセレクタがありません", line_of(text, open)));
            }
            let mut decls = vec![];
            let mut d = open + 1;
            for part in clean[open + 1..close].split(';') {
                let start = d;
                d += part.len() + 1;
                if part.trim().is_empty() {
                    continue;
                }
                let Some(colon) = part.find(':') else {
                    sheet.errors.push(format!("{} 行目: 「{}」に「:」がありません (「名前: 値;」の形で)", line_of(text, start + part.len() - part.trim_start().len()), part.trim()));
                    continue;
                };
                let prop = part[..colon].trim().to_string();
                let raw = &part[colon + 1..];
                let lead = raw.len() - raw.trim_start().len();
                let vstart = start + colon + 1 + lead;
                let value = raw.trim().to_string();
                let span = vstart..vstart + value.len();
                decls.push(Decl { prop, value, line: line_of(text, vstart), span });
            }
            for s in sel_text.split(',').filter(|s| !s.trim().is_empty()) {
                sheet.rules.push(Rule { selector: Selector::parse(s), decls: decls.clone(), line: line_of(text, at + clean[at..open].len() - clean[at..open].trim_start().len()), close });
            }
            at = close + 1;
        }
        if !clean[at..].trim().is_empty() {
            sheet.errors.push(format!("{} 行目: 「{{ … }}」の外に文字があります", line_of(text, at + clean[at..].len() - clean[at..].trim_start().len())));
        }
        sheet
    }

    /// The tokens (`:root`, and `:root.light` or `:root.dark` over it), the later ones winning.
    pub fn tokens(&self, light: bool) -> HashMap<String, String> {
        let mut out = HashMap::new();
        let theme = if light { "light" } else { "dark" };
        let rules = |pass: bool| self.rules.iter().filter(move |r| r.selector.is_root() && r.selector.parts[0].classes.is_empty() != pass);
        // the plain `:root` first, then the theme's
        for r in rules(false).chain(rules(true).filter(|r| r.selector.parts[0].classes.iter().all(|c| c == theme))) {
            for d in &r.decls {
                out.insert(d.prop.clone(), d.value.clone());
            }
        }
        out
    }

    /// The declarations that apply to the last element of `chain`, by property: the most specific rule's, the later on a tie.
    pub fn applied(&self, chain: &[El]) -> HashMap<String, Applied> {
        let mut hits: Vec<(usize, &Rule)> = self.rules.iter().enumerate().filter(|(_, r)| !r.selector.is_root() && r.selector.matches(chain)).collect();
        hits.sort_by_key(|(i, r)| (r.selector.specificity(), *i));
        let mut out = HashMap::new();
        for (i, r) in hits {
            for (k, d) in r.decls.iter().enumerate() {
                out.insert(d.prop.clone(), Applied { value: d.value.clone(), rule: i, decl: k });
            }
        }
        out
    }

    /// The rules that apply to the element, most specific last (the inspector's list).
    pub fn matching(&self, chain: &[El]) -> Vec<usize> {
        let mut hits: Vec<usize> = (0..self.rules.len()).filter(|&i| !self.rules[i].selector.is_root() && self.rules[i].selector.matches(chain)).collect();
        hits.sort_by_key(|&i| (self.rules[i].selector.specificity(), i));
        hits
    }
}

/// The text with the value at `span` replaced.
pub fn set_value(text: &str, span: &Range<usize>, value: &str) -> String {
    format!("{}{value}{}", &text[..span.start], &text[span.end..])
}

/// The text with `prop: value;` added to the rule that closes at `close`, or as a new rule `selector { … }` at the end.
pub fn add_declaration(text: &str, close: Option<usize>, selector: &str, prop: &str, value: &str) -> String {
    match close {
        Some(c) => {
            // on a line of its own, indented like the rule's other lines
            let before = text[..c].trim_end_matches([' ', '\t']);
            let sep = if before.ends_with('\n') { "" } else { "\n" };
            format!("{before}{sep}  {prop}: {value};\n{}", &text[c..])
        }
        None => {
            let sep = if text.ends_with('\n') || text.is_empty() { "" } else { "\n" };
            format!("{text}{sep}\n{selector} {{\n  {prop}: {value};\n}}\n")
        }
    }
}

/// The shape the sheet gives a scope, as one choice (the inspector's "形"): `collapsible`, `open` and `display` together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Plain,
    Fold,
    FoldClosed,
    /// A bar that chooses one of several (`segment`, `tabs`) as a pull-down: `as: dropdown`.
    Dropdown,
    Hidden,
}

impl Shape {
    pub const ALL: [Shape; 5] = [Shape::Plain, Shape::Fold, Shape::FoldClosed, Shape::Dropdown, Shape::Hidden];

    pub fn label(self) -> &'static str {
        match self {
            Shape::Plain => "そのまま",
            Shape::Fold => "折りたたみ (開いて始まる)",
            Shape::FoldClosed => "折りたたみ (閉じて始まる)",
            Shape::Dropdown => "プルダウン",
            Shape::Hidden => "隠す",
        }
    }

    /// The shape in the values that apply to a scope.
    pub fn of(applied: &HashMap<String, Applied>, tokens: &HashMap<String, String>) -> Self {
        let get = |k: &str| applied.get(k).map(|a| resolve(&a.value, tokens).into_owned());
        let on = |k: &str| get(k).and_then(|v| super::switch_of(&v));
        if get("display").is_some_and(|v| v.trim() == "none") {
            Shape::Hidden
        } else if get("as").is_some_and(|v| v.trim() == "dropdown") {
            Shape::Dropdown
        } else if on("collapsible") != Some(true) {
            Shape::Plain
        } else if on("open") == Some(false) {
            Shape::FoldClosed
        } else {
            Shape::Fold
        }
    }

    /// What the three values are for this shape (`None`: not written).
    fn values(self) -> [(&'static str, Option<&'static str>); 4] {
        let (fold, open, display, as_) = match self {
            Shape::Plain => (None, None, None, None),
            Shape::Fold => (Some("true"), None, None, None),
            Shape::FoldClosed => (Some("true"), Some("false"), None, None),
            Shape::Dropdown => (None, None, None, Some("dropdown")),
            Shape::Hidden => (None, None, Some("none"), None),
        };
        [("collapsible", fold), ("open", open), ("display", display), ("as", as_)]
    }
}

/// The text with the rule `selector { … }` giving `shape`: its `collapsible`, `open` and `display` are written, changed or taken
/// out (the rule is made when it is not there, and goes when nothing is left in it).
pub fn set_shape(text: &str, selector: &str, shape: Shape) -> String {
    let mut text = text.to_string();
    for (prop, value) in shape.values() {
        let sheet = Sheet::parse(&text);
        let rule = sheet.rules.iter().find(|r| r.selector.text == selector);
        let decl = rule.and_then(|r| r.decls.iter().rev().find(|d| d.prop == prop));
        text = match (decl, value) {
            (Some(d), Some(v)) => set_value(&text, &d.span, v),
            (Some(d), None) => remove_declaration(&text, &d.span),
            (None, Some(v)) => add_declaration(&text, rule.map(|r| r.close), selector, prop, v),
            (None, None) => continue,
        };
    }
    text
}

/// The text without the declaration whose value is at `span`: `prop: value;` goes, with its line when nothing else is on it, and
/// the whole rule when it was the rule's last (and no comment is left in it).
pub fn remove_declaration(text: &str, span: &Range<usize>) -> String {
    // back to the start of the declaration: just after the `;`, `{` or comment before it
    let head = &text[..span.start];
    let start = head.rfind([';', '{']).map_or(0, |i| i + 1).max(head.rfind("*/").map_or(0, |i| i + 2));
    let tail = &text[span.end..];
    let end = span.end + tail.find([';', '}']).map_or(tail.len(), |i| if tail.as_bytes()[i] == b';' { i + 1 } else { i });
    // its line too, when the declaration was alone on it
    let first = start + (text[start..].len() - text[start..].trim_start().len());
    let line_start = text[..first].rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[end..].find('\n').map_or(text.len(), |i| end + i + 1);
    let alone = text[line_start..first].trim().is_empty() && text[end..line_end].trim().is_empty();
    let (start, end) = if alone {
        (line_start, line_end)
    } else {
        // something else on the line: the declaration alone goes, with the blanks after it (before it when it ended the line)
        let blanks = text[end..].len() - text[end..].trim_start_matches([' ', '\t']).len();
        if text[end..line_end].trim().is_empty() { (text[..first].trim_end_matches([' ', '\t']).len(), end) } else { (first, end + blanks) }
    };
    let out = format!("{}{}", &text[..start], &text[end..]);
    // the rule left empty goes as well: from the end of what is before it to its `}`
    let (Some(open), Some(close)) = (out[..start].rfind('{'), out[start..].find('}').map(|i| start + i)) else { return out };
    if !out[open + 1..close].trim().is_empty() {
        return out;
    }
    let before = &out[..open];
    let rule_start = before.rfind('}').map_or(0, |i| i + 1).max(before.rfind("*/").map_or(0, |i| i + 2));
    let after = out[close + 1..].strip_prefix('\n').unwrap_or(&out[close + 1..]);
    format!("{}\n{}", out[..rule_start].trim_end(), after.trim_start_matches('\n')).trim_start().to_string()
}

// ---- values ----

/// `var(name)` resolved through the tokens (a few steps, so a token may name another), and every `calc(…)` in the value worked
/// out to its number: `calc(var(item-gap) * 2)`, `calc(var(panel-width) / 2 - 8) 3`.
pub fn resolve<'a>(value: &'a str, tokens: &'a HashMap<String, String>) -> std::borrow::Cow<'a, str> {
    resolve_in(value, tokens, 0)
}

fn resolve_in<'a>(value: &'a str, tokens: &'a HashMap<String, String>, depth: u8) -> std::borrow::Cow<'a, str> {
    let mut v = std::borrow::Cow::Borrowed(value.trim());
    for _ in 0..8 {
        let Some(name) = v.strip_prefix("var(").and_then(|r| r.strip_suffix(')')).filter(|n| !n.contains('(')) else { break };
        match tokens.get(name.trim()) {
            Some(t) => v = std::borrow::Cow::Owned(t.trim().to_string()),
            None => break,
        }
    }
    if !v.contains("calc(") || depth > 8 {
        return v;
    }
    // each `calc(…)` (to its own closing bracket) becomes its number; one that cannot be worked out stays as written (and the value
    // is then not a number: it is left out, as any value that cannot be read)
    let mut out = String::new();
    let mut rest: &str = &v;
    while let Some(at) = rest.find("calc(") {
        out.push_str(&rest[..at]);
        let body = &rest[at + 5..];
        let mut level = 1;
        let end = body.char_indices().find(|(_, c)| {
            level += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            level == 0
        });
        let Some((end, _)) = end else {
            out.push_str(&rest[at..]);
            rest = "";
            break;
        };
        match (Calc { s: &body.as_bytes()[..end], i: 0, tokens, depth }).all() {
            Some(x) if x.is_finite() => out.push_str(&number_text(x)),
            _ => out.push_str(&rest[at..at + 5 + end + 1]),
        }
        rest = &body[end + 1..];
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// The arithmetic of a `calc(…)`: numbers (`8`, `8px`), `var(name)` (the token's first number), `+ - * /` and brackets.
struct Calc<'a> {
    s: &'a [u8],
    i: usize,
    tokens: &'a HashMap<String, String>,
    depth: u8,
}

impl Calc<'_> {
    fn all(&mut self) -> Option<f32> {
        let x = self.sum()?;
        self.space();
        (self.i == self.s.len()).then_some(x)
    }

    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let hit = self.s.get(self.i) == Some(&c);
        self.i += usize::from(hit);
        hit
    }

    fn sum(&mut self) -> Option<f32> {
        let mut x = self.product()?;
        loop {
            if self.eat(b'+') {
                x += self.product()?;
            } else if self.eat(b'-') {
                x -= self.product()?;
            } else {
                return Some(x);
            }
        }
    }

    fn product(&mut self) -> Option<f32> {
        let mut x = self.one()?;
        loop {
            if self.eat(b'*') {
                x *= self.one()?;
            } else if self.eat(b'/') {
                x /= self.one()?;
            } else {
                return Some(x);
            }
        }
    }

    fn one(&mut self) -> Option<f32> {
        if self.eat(b'-') {
            return self.one().map(|x| -x);
        }
        if self.eat(b'(') {
            let x = self.sum()?;
            return self.eat(b')').then_some(x);
        }
        let rest = std::str::from_utf8(&self.s[self.i..]).ok()?;
        if let Some(r) = rest.strip_prefix("var(") {
            let end = r.find(')')?;
            self.i += 4 + end + 1;
            let value = self.tokens.get(r[..end].trim())?;
            return numbers(&resolve_in(value, self.tokens, self.depth + 1)).first().copied();
        }
        let len = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
        let x: f32 = rest[..len].parse().ok()?;
        self.i += len;
        if self.s[self.i..].starts_with(b"px") {
            self.i += 2;
        }
        Some(x)
    }
}

/// `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)`, `rgba(r, g, b, a)` (a from 0 to 1), `gray(level)` (through `gray`, the panel grey
/// of that level on the theme in use: `theme::gray`).
pub fn color(v: &str, gray: impl Fn(u8) -> Color32) -> Option<Color32> {
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        let n = |s: &str| u8::from_str_radix(s, 16).ok();
        return match h.len() {
            3 => {
                let d = |i: usize| n(&h[i..i + 1]).map(|x| x * 17);
                Some(Color32::from_rgb(d(0)?, d(1)?, d(2)?))
            }
            6 => Some(Color32::from_rgb(n(&h[0..2])?, n(&h[2..4])?, n(&h[4..6])?)),
            8 => Some(Color32::from_rgba_unmultiplied(n(&h[0..2])?, n(&h[2..4])?, n(&h[4..6])?, n(&h[6..8])?)),
            _ => None,
        };
    }
    let args = |name: &str| -> Option<Vec<f32>> { v.strip_prefix(name)?.trim().strip_prefix('(')?.strip_suffix(')').map(|a| a.split(',').filter_map(|x| x.trim().parse().ok()).collect()) };
    if let Some(a) = args("rgba").filter(|a| a.len() == 4) {
        return Some(Color32::from_rgba_unmultiplied(a[0] as u8, a[1] as u8, a[2] as u8, (a[3].clamp(0.0, 1.0) * 255.0).round() as u8));
    }
    if let Some(a) = args("rgb").filter(|a| a.len() == 3) {
        return Some(Color32::from_rgb(a[0] as u8, a[1] as u8, a[2] as u8));
    }
    if let Some(a) = args("gray").filter(|a| a.len() == 1) {
        return Some(gray(a[0].clamp(0.0, 255.0) as u8));
    }
    None
}

/// The colour written back by the inspector: `#rrggbb`, or `#rrggbbaa` when not opaque.
pub fn color_text(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// The numbers of a value: `8`, `8px`, `8 3` (a pair).
pub fn numbers(v: &str) -> Vec<f32> {
    v.split_whitespace().filter_map(|x| x.trim_end_matches("px").parse().ok()).collect()
}

/// A number written back: no trailing zeros.
pub fn number_text(x: f32) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(s: &str) -> Vec<El> {
        s.split_whitespace().map(El::parse).collect()
    }

    const TEXT: &str = "/* the tokens */\n:root { accent: #1a5a82; row-gap: 5; }\n:root.light { accent: #2266aa; }\nbutton { rounding: 4; }\nbutton.primary { fill: var(accent); }\npanel#schematic button { color: #fff; }\nsection > heading, .hint { color: gray(160); }\n";

    #[test]
    fn rules_tokens_and_places_are_read() {
        let s = Sheet::parse(TEXT);
        assert!(s.errors.is_empty(), "{:?}", s.errors);
        assert_eq!(s.rules.len(), 7, "the comma list is two rules");
        assert_eq!(s.tokens(false)["accent"], "#1a5a82");
        assert_eq!(s.tokens(true)["accent"], "#2266aa", "the light theme's over the plain one");
        assert_eq!(s.tokens(true)["row-gap"], "5");
        let d = &s.rules[3].decls[0];
        assert_eq!((d.prop.as_str(), d.line, &TEXT[d.span.clone()]), ("fill", 5, "var(accent)"));
    }

    #[test]
    fn the_more_specific_rule_and_the_ancestors_decide() {
        let s = Sheet::parse(TEXT);
        let a = s.applied(&chain("window panel#schematic section button.primary"));
        assert_eq!(a["rounding"].value, "4");
        assert_eq!(a["fill"].value, "var(accent)");
        assert_eq!(a["color"].value, "#fff", "inside panel#schematic");
        assert!(!s.applied(&chain("panel#board button.primary")).contains_key("color"), "another panel");
        assert_eq!(s.applied(&chain("panel section frame heading"))["color"].value, "gray(160)", "an ancestor at any depth");
        assert_eq!(s.applied(&chain("text.hint"))["color"].value, "gray(160)");
        assert!(s.applied(&chain("heading")).is_empty());
        assert_eq!(s.matching(&chain("panel#schematic button.primary")).len(), 3);
    }

    #[test]
    fn values_are_read_and_written_back_in_place() {
        let s = Sheet::parse(TEXT);
        let tokens = s.tokens(false);
        let g = |l: u8| Color32::from_gray(l);
        assert_eq!(color(&resolve("var(accent)", &tokens), g), Some(Color32::from_rgb(0x1a, 0x5a, 0x82)));
        assert_eq!(color("gray(160)", g), Some(Color32::from_gray(160)));
        assert_eq!(color("#fff", g), Some(Color32::WHITE));
        assert_eq!(color("rgba(255, 0, 0, 0.5)", g).map(|c| c.to_srgba_unmultiplied()[3]), Some(128));
        assert_eq!(numbers("8 3px"), vec![8.0, 3.0]);
        let d = &s.rules[2].decls[0];
        let changed = set_value(TEXT, &d.span, "6");
        assert_eq!(Sheet::parse(&changed).applied(&chain("button"))["rounding"].value, "6");
        let added = add_declaration(TEXT, Some(s.rules[2].close), "button", "padding", "8 3");
        assert_eq!(Sheet::parse(&added).applied(&chain("button"))["padding"].value, "8 3");
        let new_rule = add_declaration(TEXT, None, "heading.big", "font-size", "18");
        assert_eq!(Sheet::parse(&new_rule).applied(&chain("heading.big"))["font-size"].value, "18");
        assert_eq!((color_text(Color32::from_rgb(1, 2, 255)), number_text(4.50)), ("#0102ff".to_string(), "4.5".to_string()));
    }

    /// The shape as one choice: the three values are written together, read back, and gone again with the rule.
    #[test]
    fn a_shape_is_written_read_back_and_taken_out() {
        let base = "card { gap: 4; }\n";
        let chain = [El::parse("group#shops")];
        let none = HashMap::new();
        let shape = |t: &str| Shape::of(&Sheet::parse(t).applied(&chain), &none);
        let mut text = base.to_string();
        for s in [Shape::FoldClosed, Shape::Fold, Shape::Hidden, Shape::Dropdown, Shape::FoldClosed] {
            text = set_shape(&text, "group#shops", s);
            assert!(Sheet::parse(&text).errors.is_empty(), "{text}");
            assert_eq!(shape(&text), s, "{text}");
        }
        assert!(!text.contains("display") && !text.contains("dropdown"), "the hiding and the pull-down go when it folds: {text}");
        // a value of another kind in the rule stays
        let kept = set_shape(&add_declaration(&text, Sheet::parse(&text).rules.last().map(|r| r.close), "group#shops", "gap", "2"), "group#shops", Shape::Plain);
        assert!(kept.contains("gap: 2") && !kept.contains("collapsible") && !kept.contains("open"), "{kept}");
        assert_eq!(set_shape(&text, "group#shops", Shape::Plain).trim(), base.trim(), "nothing left: the rule goes");
    }

    /// A rule for a state applies only while the element is so, and wins over the plain rule of the same element.
    #[test]
    fn a_state_rule_applies_only_in_that_state() {
        let sheet = Sheet::parse("section:open { fill: #111111; }\nsection { fill: #222222; gap: 3; }\npanel#left:disabled button { color: #333333; }");
        assert!(sheet.errors.is_empty(), "{:?}", sheet.errors);
        let fill = |el: &str| sheet.applied(&[El::parse(el)])["fill"].value.clone();
        assert_eq!((fill("section:open"), fill("section:closed"), fill("section")), ("#111111".into(), "#222222".to_string(), "#222222".to_string()));
        assert_eq!(sheet.applied(&[El::parse("section:open")])["gap"].value, "3", "the plain rule's other values still apply");
        let button = |panel: &str| sheet.applied(&[El::parse(panel), El::parse("button")]).contains_key("color");
        assert_eq!((button("panel#left:disabled"), button("panel#left")), (true, false), "an ancestor's state");
        assert_eq!((El::parse("section:open").text(), El::parse("section:open").plain()), ("section:open".to_string(), "section".to_string()));
    }

    /// A value worked out from the tokens: `calc(…)` with numbers, `var`, the four operations and brackets, also as one of a pair.
    #[test]
    fn a_calc_is_worked_out_from_the_tokens() {
        let sheet = Sheet::parse(":root { gap: 6; wide: calc(var(gap) * 2); loop: calc(var(loop) + 1); }\ncard { padding: calc(var(wide) / 4 + 1) calc((var(gap) - 2px) * -0.5); gap: calc(var(nothing) * 2); }");
        assert!(sheet.errors.is_empty(), "{:?}", sheet.errors);
        let tokens = sheet.tokens(false);
        let applied = sheet.applied(&[El::parse("card")]);
        let value = |k: &str| resolve(&applied[k].value, &tokens).into_owned();
        assert_eq!(numbers(&value("padding")), vec![4.0, -2.0]);
        assert_eq!(numbers(&resolve("var(wide)", &tokens)), vec![12.0], "a token that is itself worked out");
        assert!(numbers(&value("gap")).is_empty(), "an unknown token: no number, the value is left out");
        assert!(numbers(&resolve("var(loop)", &tokens)).is_empty(), "a token of itself ends");
        assert_eq!(resolve("calc(1 + 2 * 3)", &tokens), "7");
    }

    /// A value taken out: its line goes, the others stay as written; the last one takes its rule along.
    #[test]
    fn a_declaration_is_removed_with_its_line_and_an_empty_rule() {
        let text = "/* note */\n:root {\n  gap: 4;\n}\n\nbutton {\n  fill: #112233; /* why */\n  color: #ffffff;\n  rounding: 3; padding: 8 3;\n}\n";
        let sheet = Sheet::parse(text);
        let span = |prop: &str| sheet.rules.iter().flat_map(|r| &r.decls).find(|d| d.prop == prop).unwrap().span.clone();
        let gone = |prop: &str| remove_declaration(text, &span(prop));
        assert_eq!(gone("color"), text.replace("  color: #ffffff;\n", ""));
        assert_eq!(gone("fill"), text.replace("fill: #112233; ", ""), "the comment after it stays, so does the line");
        assert_eq!(gone("rounding"), text.replace("rounding: 3; ", ""));
        assert_eq!(gone("padding"), text.replace("; padding: 8 3;", ";"));
        assert_eq!(gone("gap"), "/* note */\nbutton {\n  fill: #112233; /* why */\n  color: #ffffff;\n  rounding: 3; padding: 8 3;\n}\n", "the emptied rule goes");
        // what is left reads without a mistake
        for p in ["color", "fill", "rounding", "padding", "gap"] {
            assert!(Sheet::parse(&gone(p)).errors.is_empty(), "{p}");
        }
        // no `;` after the last one
        let text = "a { fill: #000000; color: #fff }";
        let s = Sheet::parse(text);
        assert_eq!(remove_declaration(text, &s.rules[0].decls[1].span), "a { fill: #000000; }");
        assert_eq!(remove_declaration("a { color: #fff }\nb { gap: 2; }", &Sheet::parse("a { color: #fff }").rules[0].decls[0].span), "b { gap: 2; }");
    }

    #[test]
    fn mistakes_are_named_with_their_line() {
        let s = Sheet::parse("button { color #fff; }\n\nheading { size: 3;\n");
        assert!(s.errors[0].starts_with("1 行目") && s.errors[0].contains("「:」"), "{:?}", s.errors);
        assert!(s.errors.iter().any(|e| e.starts_with("3 行目") && e.contains("「}」")), "{:?}", s.errors);
        // a comment with Japanese in it keeps the places of what follows
        let t = "/* 色の決まり */ button { color: #abc; }";
        let s = Sheet::parse(t);
        assert_eq!(&t[s.rules[0].decls[0].span.clone()], "#abc");
    }
}
