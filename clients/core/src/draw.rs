//! Draw lines (docs/draw.md): shapes, ink and the answer card on the
//! client's overlay. Mirror of `src/freefall/draw.py` and
//! `app/Sources/FreefallCore/Draw.swift` + `DrawGeometry.swift`. They never
//! post input.
//!
//! ```text
//! box X Y W H ["label"] | box #N          circle X Y R | circle #N
//! ellipse X Y W H | ellipse #N            line X1 Y1 X2 Y2
//! arrow X1 Y1 X2 Y2 ["label"] | arrow #N  stroke X1 Y1 X2 Y2 ...
//! step K X Y ["label"] | step K #N        label X Y "text" | label #N "text"
//! card X Y "text" | card #N "text"        text X Y "text"
//! pen X Y DX DY ...    marker X Y DX DY ...
//! erase @id | erase X Y W H               clear
//! answer "markdown" | answer #N "..." | answer X Y "..."
//! ```
//!
//! Options: `@id` (or `id=name`), `color=NAME|#RRGGBB[AA]` (or a bare colour
//! name), `keep`, `icon=NAME`, `width=N`, `speed=N|slow|normal|fast`,
//! `straight`. The brain sends every line in this canonical form; the client
//! checks it again (text that asks for a password, sizes, the frame) because
//! it is the last stop before the screen.

use crate::lines::{int, unquote};
use crate::plan::Mapping;

pub const MAX_LABEL: usize = 120;
pub const MAX_TEXT: usize = 120;
pub const MAX_CARD: usize = 600;
pub const MAX_ANSWER: usize = 4000;
pub const MAX_STROKE_POINTS: usize = 48;
pub const MAX_INK_MOVES: usize = 64;
pub const MAX_STEP: i64 = 99;
pub const MAX_WIDTH: i64 = 24;
pub const MIN_SPEED: i64 = 50;
pub const MAX_SPEED: i64 = 4000;
pub const MAX_ON_SCREEN: usize = 24;
pub const MAX_KEPT: usize = 8;
/// Seconds a drawing that is not kept stays before it fades (as on macOS).
pub const LIFE: f64 = 6.0;
pub const FADE_IN: f64 = 0.15;
pub const FADE_OUT: f64 = 0.8;
/// A colour's alpha (#RRGGBBAA) is at least this: no near-invisible marks.
pub const MIN_ALPHA: u32 = 0x40;
pub const COLORS: [(&str, u32); 15] = [
    ("red", 0xFF3B30),
    ("orange", 0xFF9500),
    ("yellow", 0xFFCC00),
    ("green", 0x34C759),
    ("mint", 0x00C7BE),
    ("teal", 0x30B0C7),
    ("cyan", 0x32ADE6),
    ("blue", 0x007AFF),
    ("indigo", 0x5856D6),
    ("purple", 0xAF52DE),
    ("pink", 0xFF2D55),
    ("brown", 0xA2845E),
    ("gray", 0x8E8E93),
    ("white", 0xFFFFFF),
    ("black", 0x000000),
];
/// Icons a drawing may not wear: they would pass a mark off as the system's.
pub const REFUSED_ICONS: [&str; 2] = ["apple.logo", "applelogo"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    Box,
    Highlight,
    Circle,
    Ellipse,
    Line,
    Arrow,
    Stroke,
    Step,
    Label,
    Card,
    Text,
    Pen,
    Marker,
    Erase,
    Answer,
    Clear,
}

impl Shape {
    /// The shape a verb names (aliases included), None for any other verb.
    pub fn from_verb(verb: &str) -> Option<Shape> {
        use Shape::*;
        Some(match verb {
            "box" | "rect" | "rectangle" => Box,
            "highlight" => Highlight,
            "circle" => Circle,
            "ellipse" | "oval" => Ellipse,
            "line" => Line,
            "arrow" => Arrow,
            "stroke" | "polyline" => Stroke,
            "step" | "badge" => Step,
            "label" => Label,
            "card" | "callout" => Card,
            "text" => Text,
            "pen" => Pen,
            "marker" | "highlighter" => Marker,
            "erase" | "eraser" => Erase,
            "answer" => Answer,
            "clear" => Clear,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        use Shape::*;
        match self {
            Box => "box",
            Highlight => "highlight",
            Circle => "circle",
            Ellipse => "ellipse",
            Line => "line",
            Arrow => "arrow",
            Stroke => "stroke",
            Step => "step",
            Label => "label",
            Card => "card",
            Text => "text",
            Pen => "pen",
            Marker => "marker",
            Erase => "erase",
            Answer => "answer",
            Clear => "clear",
        }
    }

    /// Takes `#N` (an element of the turn's table) instead of a place.
    pub fn takes_element(self) -> bool {
        use Shape::*;
        matches!(
            self,
            Box | Highlight | Circle | Ellipse | Arrow | Step | Label | Card | Answer
        )
    }
    fn takes_label(self) -> bool {
        use Shape::*;
        matches!(self, Box | Highlight | Circle | Ellipse | Arrow | Step)
    }
    pub fn needs_text(self) -> bool {
        use Shape::*;
        matches!(self, Label | Card | Text | Answer)
    }
    fn takes_width(self) -> bool {
        use Shape::*;
        matches!(
            self,
            Line | Arrow | Stroke | Pen | Marker | Box | Highlight | Circle | Ellipse
        )
    }
    fn takes_icon(self) -> bool {
        use Shape::*;
        matches!(self, Label | Card | Step | Answer)
    }
    fn paced(self) -> bool {
        matches!(self, Shape::Stroke | Shape::Pen | Shape::Marker)
    }
    /// Ink drawn at a pace (pen, marker).
    pub fn is_ink(self) -> bool {
        matches!(self, Shape::Pen | Shape::Marker)
    }
    fn needs(self) -> &'static str {
        use Shape::*;
        match self {
            Box => "box needs X Y W H or #N",
            Highlight => "highlight needs X Y W H",
            Ellipse => "ellipse needs X Y W H or #N",
            Circle => "circle needs X Y R",
            Line => "line needs X1 Y1 X2 Y2",
            Arrow => "arrow needs X1 Y1 X2 Y2",
            Label => "label needs X Y \"text\" or #N \"text\"",
            Card => "card needs X Y \"text\" or #N \"text\"",
            Text => "text needs X Y \"text\"",
            Stroke => "stroke needs 2-48 points: X1 Y1 X2 Y2 ...",
            Pen => "pen needs X Y then moves DX DY",
            Marker => "marker needs X Y then moves DX DY",
            Step => "step needs K X Y or K #N",
            Erase => "erase needs @id or X Y W H",
            Answer => "answer needs \"text\" (answer \"...\", answer #N \"...\", answer X Y \"...\")",
            Clear => "clear takes nothing",
        }
    }
}

/// One parsed draw line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DrawSpec {
    pub shape: Option<Shape>,
    /// Frame pixels as written: box/ellipse/erase X Y W H, circle X Y R,
    /// line/arrow X1 Y1 X2 Y2, stroke X1 Y1 ..., pen/marker X Y DX DY ...,
    /// step/label/card/text/answer X Y. Empty with `element` or `answer "..."`.
    pub nums: Vec<i64>,
    pub element: Option<u32>,
    /// K of `step K ...`.
    pub step: Option<u32>,
    /// The label, or the text of label, card, text and answer.
    pub text: Option<String>,
    pub id: Option<String>,
    pub color: Option<String>,
    pub keep: bool,
    pub icon: Option<String>,
    pub width: Option<u32>,
    pub speed: Option<u32>,
    pub straight: bool,
}

impl DrawSpec {
    pub fn shape(&self) -> Shape {
        self.shape.unwrap_or(Shape::Clear)
    }
    pub fn new(shape: Shape) -> DrawSpec {
        DrawSpec {
            shape: Some(shape),
            ..Default::default()
        }
    }
    /// The four lines every client has drawn since v1, with nothing new on them.
    pub fn is_v1(&self) -> bool {
        let plain = self.element.is_none()
            && self.text.is_none()
            && self.id.is_none()
            && self.color.is_none()
            && !self.keep
            && self.width.is_none();
        plain
            && matches!(
                self.shape(),
                Shape::Circle | Shape::Arrow | Shape::Highlight | Shape::Clear
            )
    }
}

/// Split on spaces and commas outside quotes. A quote that never closes is an error.
fn tokens(rest: &str) -> Result<Vec<&str>, String> {
    let mut out = Vec::new();
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() || c == b',' {
            i += 1;
            continue;
        }
        // Non-ASCII whitespace (no-break space and the like) separates too.
        if let Some(ch) = rest[i..].chars().next()
            && ch.is_whitespace()
        {
            i += ch.len_utf8();
            continue;
        }
        let start = i;
        if c == b'"' || c == b'\'' {
            i += 1;
            let mut closed = false;
            while i < b.len() {
                if b[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if b[i] == c {
                    closed = true;
                    i += 1;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err("unterminated quoted string".into());
            }
            out.push(&rest[start..i.min(b.len())]);
            continue;
        }
        while i < b.len() {
            let d = b[i];
            if d.is_ascii_whitespace() || d == b',' || d == b'"' || d == b'\'' {
                break;
            }
            let ch = rest[i..].chars().next().unwrap_or(' ');
            if ch.is_whitespace() {
                break;
            }
            i += ch.len_utf8();
        }
        out.push(&rest[start..i]);
    }
    Ok(out)
}

fn quoted(t: &str) -> bool {
    t.len() >= 2 && t.starts_with(['"', '\'']) && t.chars().next() == t.chars().last()
}

fn number(t: &str) -> Option<i64> {
    int(Some(t)).ok()
}

fn element_ref(t: &str) -> Option<u32> {
    let d = t.strip_prefix('#')?;
    if d.is_empty() || d.len() > 6 || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    d.parse().ok()
}

/// Python's `str.isprintable` closely enough: no control or format
/// characters, no line or paragraph separators.
fn printable(c: char) -> bool {
    !(c.is_control()
        || matches!(c, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{FEFF}')
        || ('\u{200B}'..='\u{200F}').contains(&c)
        || ('\u{2028}'..='\u{202E}').contains(&c)
        || ('\u{2060}'..='\u{206F}').contains(&c)
        || ('\u{FFF9}'..='\u{FFFB}').contains(&c)
        || (c.is_whitespace() && c != ' '))
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// True when the text asks the user for a password or a code: Freefall never
/// asks on screen (a drawing that did could pass for a system prompt).
/// Mirror of `_ASKS_SECRET` in draw.py and `DrawParser.asksForSecret`.
pub fn asks_for_secret(text: &str) -> bool {
    const ASKS: [&str; 20] = [
        "enter",
        "type",
        "give",
        "send",
        "share",
        "tell",
        "provide",
        "paste",
        "input",
        "write",
        "reenter",
        "re-enter",
        "confirm",
        "submit",
        "say",
        "read out",
        "what's",
        "what is",
        "what\u{2019}s",
        "re enter",
    ];
    const QUALIFIERS: [&str; 9] = [
        "verification",
        "security",
        "one-time",
        "one time",
        "2fa",
        "login",
        "sms",
        "authentication",
        "one\u{2011}time",
    ];
    let s: Vec<char> = text.to_lowercase().chars().collect();
    let at = |i: usize, w: &str| -> Option<usize> {
        let w: Vec<char> = w.chars().collect();
        (s.len() >= i + w.len() && s[i..i + w.len()] == w[..]).then_some(i + w.len())
    };
    let boundary = |i: usize| -> bool {
        let before = i > 0 && word_char(s[i - 1]);
        let after = i < s.len() && word_char(s[i]);
        before != after
    };
    let noun_at = |j: usize| -> bool {
        if !boundary(j) {
            return false;
        }
        let mut ends: Vec<usize> = ["password", "passcode", "passphrase", "pin"]
            .iter()
            .filter_map(|w| at(j, w))
            .collect();
        for q in QUALIFIERS {
            if let Some(e) = at(j, q)
                && let Some(e) = at(e, " code")
            {
                ends.push(e);
            }
        }
        ends.into_iter().any(|e| {
            let e2 = if e < s.len() && s[e] == 's' { e + 1 } else { e };
            boundary(e) || boundary(e2)
        })
    };
    for i in 0..s.len() {
        if !boundary(i) || !(i == 0 || !word_char(s[i - 1])) {
            continue;
        }
        for w in ASKS {
            let Some(end) = at(i, w) else { continue };
            if !boundary(end) {
                continue;
            }
            // Up to 30 characters (no '.' or newline) before the noun.
            for gap in 0..=30 {
                let j = end + gap;
                if j > s.len() {
                    break;
                }
                if gap > 0 && matches!(s[j - 1], '.' | '\n') {
                    break;
                }
                if noun_at(j) {
                    return true;
                }
            }
        }
    }
    false
}

/// Markdown links become their plain text: nothing on the overlay opens a
/// page in one click (`[text](url)` -> text, `<https://x>` -> https://x).
pub fn strip_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(['[', '<']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if tail.starts_with('[')
            && let Some(close) = tail.find(']')
            && !tail[1..close].contains(['\n', '['])
            && tail[close + 1..].starts_with('(')
            && let Some(end) = tail[close + 2..].find(')')
            && !tail[close + 2..close + 2 + end].contains('\n')
        {
            out.push_str(&tail[1..close]);
            rest = &tail[close + 2 + end + 1..];
            continue;
        }
        if tail.starts_with('<')
            && let Some(end) = tail.find('>')
        {
            let inner = &tail[1..end];
            let scheme_ok = inner.split_once(':').is_some_and(|(s, _)| {
                s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                    && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
            });
            if scheme_ok && !inner.contains(char::is_whitespace) {
                out.push_str(inner);
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

fn text_of(raw: &str, shape: Shape) -> Result<String, String> {
    let verb = shape.name();
    let mut text = unquote(raw)?;
    if matches!(shape, Shape::Card | Shape::Answer) {
        let limit = if shape == Shape::Card { MAX_CARD } else { MAX_ANSWER };
        text = text.trim().to_string();
        if text.is_empty() {
            return Err(format!("{verb} needs text"));
        }
        if text.chars().count() > limit {
            return Err(format!("{verb} text longer than {limit} chars"));
        }
        if text.chars().any(|c| !(printable(c) || c == '\n' || c == '\t')) {
            return Err(format!("{verb} text has control characters"));
        }
        text = strip_links(&text);
    } else {
        text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let limit = if shape == Shape::Text { MAX_TEXT } else { MAX_LABEL };
        if shape.needs_text() && text.is_empty() {
            return Err(format!("{verb} needs text"));
        }
        if text.chars().count() > limit || !text.chars().all(printable) {
            return Err(format!("{verb} text must be 1-{limit} printable chars on one line"));
        }
    }
    if asks_for_secret(&text) {
        return Err(format!(
            "{verb} text asks for a password or code: Freefall never asks for one on screen"
        ));
    }
    Ok(text)
}

fn color_value(c: &str) -> Option<String> {
    let l = c.to_ascii_lowercase();
    if COLORS.iter().any(|(n, _)| *n == l) {
        return Some(l);
    }
    let hex = l.strip_prefix('#')?;
    ((hex.len() == 6 || hex.len() == 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(l)
}

fn options(spec: &mut DrawSpec, shape: Shape, opts: &[&str]) -> Result<(), String> {
    let verb = shape.name();
    for &o in opts {
        let (key, value) = match o.split_once('=') {
            Some((k, v)) => (k.to_ascii_lowercase(), Some(v)),
            None => (o.to_ascii_lowercase(), None),
        };
        if o.starts_with('@') || (key == "id" && value.is_some()) {
            let name = if let Some(n) = o.strip_prefix('@') {
                n
            } else {
                value.unwrap_or("")
            };
            let ok = (1..=24).contains(&name.len())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            if !ok {
                return Err(format!("bad id {o:?}: 1-24 letters, digits, - or _"));
            }
            spec.id = Some(name.into());
        } else if key == "keep" && value.is_none() {
            spec.keep = true;
        } else if key == "straight" && value.is_none() && shape == Shape::Arrow {
            spec.straight = true;
        } else if (matches!(key.as_str(), "color" | "colour") && value.is_some())
            || (value.is_none() && COLORS.iter().any(|(n, _)| *n == key))
        {
            let c = value.unwrap_or(&key);
            let Some(v) = color_value(c) else {
                return Err(format!(
                    "unknown color {c:?}: use a name (red, orange, yellow, green, mint, teal...) or #RRGGBB"
                ));
            };
            if v.len() == 9 && u32::from_str_radix(&v[7..], 16).unwrap_or(0) < MIN_ALPHA {
                return Err(format!(
                    "color {c:?} is nearly invisible: alpha at least {MIN_ALPHA:02x}"
                ));
            }
            spec.color = Some(v);
        } else if key == "icon" && shape.takes_icon() && value.is_some() {
            let v = value.unwrap_or("");
            let ok = (1..=48).contains(&v.len())
                && v.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.');
            if !ok {
                return Err(format!("bad icon {v:?}: an SF Symbol name like star.fill"));
            }
            if REFUSED_ICONS.contains(&v) {
                return Err(format!(
                    "icon {v:?} is not allowed: a drawing never wears the system's marks"
                ));
            }
            spec.icon = Some(v.into());
        } else if key == "width" && shape.takes_width() && value.is_some() {
            match value.and_then(number) {
                Some(w) if (1..=MAX_WIDTH).contains(&w) => spec.width = Some(w as u32),
                _ => return Err(format!("width must be 1-{MAX_WIDTH}")),
            }
        } else if key == "speed" && shape.paced() && value.is_some() {
            let v = value.unwrap_or("");
            let s = match v.to_ascii_lowercase().as_str() {
                "slow" => Some(300),
                "normal" => Some(700),
                "fast" => Some(1600),
                _ => number(v),
            };
            match s {
                Some(s) if (MIN_SPEED..=MAX_SPEED).contains(&s) => spec.speed = Some(s as u32),
                _ => return Err(format!("speed must be slow, normal, fast or {MIN_SPEED}-{MAX_SPEED}")),
            }
        } else {
            return Err(format!("unknown {verb} option {o:?}"));
        }
    }
    Ok(())
}

/// One draw line after its verb (`rest`). Checks everything a line can say
/// on its own; the frame (every point inside the screenshot) is checked
/// when it is placed ([`place`]).
pub fn parse(shape: Shape, rest: &str) -> Result<DrawSpec, String> {
    let mut spec = DrawSpec::new(shape);
    if shape == Shape::Clear {
        return if rest.trim().is_empty() {
            Ok(spec)
        } else {
            Err("clear takes nothing".into())
        };
    }
    let mut toks = tokens(rest)?;
    if shape == Shape::Answer
        && let Some(first) = toks.first_mut()
        && let Some(t) = first.strip_prefix(':')
    {
        if t.is_empty() {
            toks.remove(0);
        } else {
            *first = t;
        }
    }
    let first = toks.first().copied().unwrap_or("");
    let starts = !first.is_empty()
        && (number(first).is_some()
            || element_ref(first).is_some()
            || quoted(first)
            || (shape == Shape::Erase && first.starts_with('@')));
    let body;
    if shape == Shape::Answer && !toks.is_empty() && !starts {
        // `answer The menu is at the top`: the rest is the text.
        body = format!(
            "\"{}\"",
            rest.trim().trim_start_matches(':').trim().replace('"', "\\\"")
        );
        toks = vec![body.as_str()];
    } else if !starts {
        return Err(shape.needs().into());
    }
    let mut i = 0;
    if shape == Shape::Step {
        let k = number(first).ok_or(shape.needs())?;
        if !(1..=MAX_STEP).contains(&k) {
            return Err(format!("step number must be 1-{MAX_STEP}"));
        }
        spec.step = Some(k as u32);
        i = 1;
    }
    if let Some(n) = toks.get(i).and_then(|t| element_ref(t)) {
        if !shape.takes_element() {
            return Err(format!("{} takes coordinates, not #N", shape.name()));
        }
        spec.element = Some(n);
        i += 1;
    } else {
        while let Some(v) = toks.get(i).and_then(|t| number(t)) {
            spec.nums.push(v);
            i += 1;
        }
    }
    if let Some(t) = toks.get(i).filter(|t| quoted(t)) {
        let text = text_of(t, shape)?;
        if !(shape.takes_label() || shape.needs_text()) {
            return Err(format!("{} takes no text", shape.name()));
        }
        spec.text = Some(text);
        i += 1;
    }
    options(&mut spec, shape, &toks[i..])?;
    if shape.needs_text() && spec.text.is_none() {
        return Err(shape.needs().into());
    }
    if spec.element.is_some() {
        return Ok(spec);
    }
    let n = spec.nums.len();
    let v = &spec.nums;
    use Shape::*;
    let ok = match shape {
        Box | Highlight | Ellipse => n == 4,
        Circle => n == 3,
        Line | Arrow => n == 4,
        Label | Card | Text | Step => n == 2,
        Stroke => n % 2 == 0 && (4..=2 * MAX_STROKE_POINTS).contains(&n),
        Pen | Marker => {
            if !(n % 2 == 0 && (4..=2 + 2 * MAX_INK_MOVES).contains(&n)) {
                return Err(format!("{} needs X Y then 1-{MAX_INK_MOVES} moves DX DY", shape.name()));
            }
            true
        }
        Erase => {
            let only_id = n == 0 && spec.id.is_some() && spec.color.is_none() && !spec.keep;
            only_id || (n == 4 && spec.id.is_none() && spec.color.is_none() && !spec.keep)
        }
        Answer => n == 0 || n == 2,
        Clear => true,
    };
    if !ok {
        return Err(shape.needs().into());
    }
    if matches!(shape, Box | Highlight | Ellipse | Erase) && n == 4 && (v[2] <= 0 || v[3] <= 0) {
        return Err(format!("{} needs positive W H", shape.name()));
    }
    if shape == Circle && v[2] <= 0 {
        return Err("circle needs a positive R".into());
    }
    if matches!(shape, Line | Arrow) && (v[0], v[1]) == (v[2], v[3]) {
        return Err(format!("{} needs two different points", shape.name()));
    }
    Ok(spec)
}

// ------------------------------------------------------------------ geometry

pub type Pt = (f64, f64);

/// `[x, y, w, h]`.
pub type Rect = [f64; 4];

/// Where a drawing lands, in global screen coordinates (the overlay's).
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Bounds of the shape (a box, the circle's square, the path's bounds).
    pub rect: Rect,
    /// Line and arrow ends, stroke and ink points (absolute).
    pub points: Vec<Pt>,
    /// Where text, badges and cards attach.
    pub anchor: Pt,
}

impl Placement {
    fn of_rect(rect: Rect) -> Placement {
        Placement {
            rect,
            points: Vec::new(),
            anchor: (rect[0] + rect[2] / 2.0, rect[1] + rect[3]),
        }
    }
    fn at(p: Pt, unit: f64) -> Placement {
        let h = 13.0 * unit;
        Placement {
            rect: [p.0 - h, p.1 - h, 2.0 * h, 2.0 * h],
            points: Vec::new(),
            anchor: p,
        }
    }
}

pub fn bounding(pts: &[Pt]) -> Rect {
    let Some(&(x0, y0)) = pts.first() else {
        return [0.0; 4];
    };
    let (mut l, mut t, mut r, mut b) = (x0, y0, x0, y0);
    for &(x, y) in pts {
        l = l.min(x);
        t = t.min(y);
        r = r.max(x);
        b = b.max(y);
    }
    [l, t, r - l, b - t]
}

pub fn inset(r: Rect, dx: f64, dy: f64) -> Rect {
    [r[0] + dx, r[1] + dy, r[2] - 2.0 * dx, r[3] - 2.0 * dy]
}

pub fn intersects(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

pub fn contains(r: Rect, p: Pt) -> bool {
    p.0 >= r[0] && p.0 <= r[0] + r[2] && p.1 >= r[1] && p.1 <= r[1] + r[3]
}

/// Where a drawing lands. `map`: the frame the line was written for (frame
/// pixels to global coordinates; every point must be inside the frame).
/// `element`: the element's rect now (global) for `#N` lines. `bounds`: the
/// display it is on. `unit`: screen pixels per point there (DPI scale) for
/// the fixed offsets. `Ok(None)` for an `answer` with no place: the overlay
/// picks one.
pub fn place(
    spec: &DrawSpec,
    map: Option<&Mapping>,
    element: Option<Rect>,
    bounds: Option<Rect>,
    unit: f64,
) -> Result<Option<Placement>, String> {
    let shape = spec.shape();
    if let Some(el) = element {
        return place_on_element(shape, el, bounds, unit).map(Some);
    }
    let n = &spec.nums;
    if shape == Shape::Answer && n.is_empty() {
        return Ok(None);
    }
    let m = map.ok_or("no_frame_mapping")?;
    let [fw, fh] = m.frame;
    let (sx, sy) = (m.region[2] / fw as f64, m.region[3] / fh as f64);
    let outside = |what: &str| format!("bad_command: {} {what} outside the screenshot", shape.name());
    let g = |x: i64, y: i64, what: &str| m.to_global(x, y).map_err(|_| outside(what));
    let corner = |x: i64, y: i64| (m.region[0] + x as f64 * sx, m.region[1] + y as f64 * sy);
    use Shape::*;
    let p = match shape {
        Box | Highlight | Ellipse | Erase => {
            g(n[0], n[1], "corner")?;
            // A rounded extent can reach past the last pixel: keep it to the frame.
            let w = n[2].min(fw as i64 - n[0]) as f64;
            let h = n[3].min(fh as i64 - n[1]) as f64;
            let (x, y) = corner(n[0], n[1]);
            Placement::of_rect([x, y, w * sx, h * sy])
        }
        Circle => {
            let c = g(n[0], n[1], "centre")?;
            let r = n[2] as f64 * sx.max(sy);
            Placement::of_rect([c.0 - r, c.1 - r, 2.0 * r, 2.0 * r])
        }
        Line | Arrow => {
            let (a, b) = (g(n[0], n[1], "point")?, g(n[2], n[3], "point")?);
            Placement {
                rect: bounding(&[a, b]),
                points: vec![a, b],
                anchor: a,
            }
        }
        Stroke => {
            let pts = n
                .chunks(2)
                .map(|c| g(c[0], c[1], "point"))
                .collect::<Result<Vec<_>, _>>()?;
            Placement {
                rect: bounding(&pts),
                anchor: pts[0],
                points: pts,
            }
        }
        Pen | Marker => {
            let (mut x, mut y) = (n[0], n[1]);
            let mut pts = vec![g(x, y, "start")?];
            for c in n[2..].chunks(2) {
                x += c[0];
                y += c[1];
                pts.push(g(x, y, "path")?);
            }
            Placement {
                rect: bounding(&pts),
                anchor: pts[0],
                points: pts,
            }
        }
        Step | Label | Card | Text | Answer => Placement::at(g(n[0], n[1], "place")?, unit),
        Clear => return Err("bad_command: clear has no place".into()),
    };
    Ok(Some(p))
}

fn place_on_element(shape: Shape, el: Rect, bounds: Option<Rect>, unit: f64) -> Result<Placement, String> {
    let c = (el[0] + el[2] / 2.0, el[1] + el[3] / 2.0);
    use Shape::*;
    Ok(match shape {
        Box | Highlight => Placement::of_rect(inset(el, -4.0 * unit, -4.0 * unit)),
        Ellipse => Placement::of_rect(inset(el, -10.0 * unit, -8.0 * unit)),
        Circle => {
            let r = (el[2].hypot(el[3])) / 2.0 + 4.0 * unit;
            Placement::of_rect([c.0 - r, c.1 - r, 2.0 * r, 2.0 * r])
        }
        Arrow => {
            let (a, b) = arrow_to_element(el, bounds, 90.0 * unit, unit);
            Placement {
                rect: bounding(&[a, b]),
                points: vec![a, b],
                anchor: a,
            }
        }
        // Pinned to the element's left edge, like a margin number.
        Step => Placement::at((el[0] - 4.0 * unit, c.1), unit),
        Label => Placement {
            rect: el,
            points: Vec::new(),
            anchor: (c.0, el[1] + el[3] + 6.0 * unit),
        },
        Card | Answer => Placement {
            rect: el,
            points: Vec::new(),
            anchor: (el[0] + el[2] + 12.0 * unit, el[1]),
        },
        _ => return Err(format!("bad_command: {} takes coordinates, not #N", shape.name())),
    })
}

/// An arrow that comes in from outside the element (up-left first, then the
/// other corners) and stops just short of its edge.
pub fn arrow_to_element(el: Rect, bounds: Option<Rect>, reach: f64, unit: f64) -> (Pt, Pt) {
    let c = (el[0] + el[2] / 2.0, el[1] + el[3] / 2.0);
    let (minx, miny, maxx, maxy) = (el[0], el[1], el[0] + el[2], el[1] + el[3]);
    let mut start = (minx - reach, miny - reach * 0.6);
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let s = (
            if dx < 0.0 { minx } else { maxx } + dx * reach,
            if dy < 0.0 { miny } else { maxy } + dy * reach * 0.6,
        );
        if bounds.is_none_or(|b| contains(inset(b, 12.0 * unit, 12.0 * unit), s)) {
            start = s;
            break;
        }
    }
    let end = edge_point(inset(el, -6.0 * unit, -6.0 * unit), start, c);
    (start, end)
}

/// Where the segment from `p` to the centre enters `r`.
pub fn edge_point(r: Rect, p: Pt, c: Pt) -> Pt {
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    if dx == 0.0 && dy == 0.0 {
        return c;
    }
    let tx = if dx == 0.0 {
        f64::INFINITY
    } else {
        (r[2] / 2.0) / dx.abs()
    };
    let ty = if dy == 0.0 {
        f64::INFINITY
    } else {
        (r[3] / 2.0) / dy.abs()
    };
    let t = tx.min(ty).min(1.0);
    (c.0 + dx * t, c.1 + dy * t)
}

/// Control point of a curved arrow (quadratic), bending to the side that
/// points up the screen; None when straight.
pub fn arrow_control(a: Pt, b: Pt, straight: bool) -> Option<Pt> {
    if straight {
        return None;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let d = dx.hypot(dy);
    if d <= 1.0 {
        return None;
    }
    let mut n = (-dy / d, dx / d);
    if n.1 > 0.0 || (n.1 == 0.0 && n.0 > 0.0) {
        n = (-n.0, -n.1);
    }
    let bend = (d * 0.2).min(80.0);
    Some(((a.0 + b.0) / 2.0 + n.0 * bend, (a.1 + b.1) / 2.0 + n.1 * bend))
}

/// The arrow's path: a quadratic curve (or a straight segment) as a polyline.
pub fn arrow_path(a: Pt, b: Pt, straight: bool) -> Vec<Pt> {
    match arrow_control(a, b, straight) {
        None => vec![a, b],
        Some(c) => (0..=24)
            .map(|i| {
                let t = i as f64 / 24.0;
                let u = 1.0 - t;
                (
                    u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                    u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
                )
            })
            .collect(),
    }
}

/// The two back corners of an arrow head at `tip`, pointing along `angle`.
pub fn head_corners(tip: Pt, angle: f64, size: f64) -> (Pt, Pt) {
    let spread = std::f64::consts::PI / 7.0;
    (
        (
            tip.0 - (angle - spread).cos() * size,
            tip.1 - (angle - spread).sin() * size,
        ),
        (
            tip.0 - (angle + spread).cos() * size,
            tip.1 - (angle + spread).sin() * size,
        ),
    )
}

/// Catmull-Rom smoothing through every point, as a polyline (`steps` per segment).
pub fn smooth(pts: &[Pt], steps: usize) -> Vec<Pt> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for i in 0..pts.len() - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        for k in 1..=steps {
            let t = k as f64 / steps as f64;
            let u = 1.0 - t;
            let f = |a: f64, b: f64, c: f64, d: f64| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            out.push((f(p1.0, c1.0, c2.0, p2.0), f(p1.1, c1.1, c2.1, p2.1)));
        }
    }
    out
}

pub fn length(pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// The first `fraction` (0..1) of a polyline, by length.
pub fn trim(pts: &[Pt], fraction: f64) -> Vec<Pt> {
    if fraction >= 1.0 || pts.len() < 2 {
        return pts.to_vec();
    }
    let mut left = fraction.max(0.0) * length(pts);
    let mut out = vec![pts[0]];
    for w in pts.windows(2) {
        let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        if left <= d {
            let k = if d == 0.0 { 0.0 } else { left / d };
            out.push((w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k));
            return out;
        }
        out.push(w[1]);
        left -= d;
    }
    out
}

/// How long ink takes to draw at `speed` pixels per second (0.2-6 s).
pub fn ink_duration(pts: &[Pt], speed: f64) -> f64 {
    (length(pts) / speed.max(1.0)).clamp(0.2, 6.0)
}

/// `0xRRGGBB` and alpha (0..1) of a colour name or `#RRGGBB[AA]`.
pub fn rgba(s: Option<&str>) -> Option<(u32, f64)> {
    let s = s?.to_ascii_lowercase();
    if let Some((_, v)) = COLORS.iter().find(|(n, _)| *n == s) {
        return Some((*v, 1.0));
    }
    let hex = s.strip_prefix('#')?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some((v, 1.0)),
        // Never fainter than the parser's floor, whatever reached the overlay.
        8 => Some((v >> 8, (v & 0xFF).max(MIN_ALPHA) as f64 / 255.0)),
        _ => None,
    }
}

// ------------------------------------------------------------------ the board

/// One drawing on screen. Times are seconds on the board's clock.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub key: u64,
    pub spec: DrawSpec,
    /// None: an answer card with no place (the overlay puts it in a corner).
    pub place: Option<Placement>,
    pub start: f64,
    /// When it starts fading; infinity when kept.
    pub until: f64,
    /// Draw-on time (ink: its pace; shapes: a short stroke-in).
    pub draw_time: f64,
}

impl Item {
    pub fn new(key: u64, spec: DrawSpec, place: Option<Placement>, start: f64, draw_time: f64, life: f64) -> Item {
        let until = if spec.keep {
            f64::INFINITY
        } else {
            start + draw_time + life
        };
        Item {
            key,
            spec,
            place,
            start,
            until,
            draw_time,
        }
    }
    pub fn kept(&self) -> bool {
        self.until == f64::INFINITY
    }
    pub fn name(&self) -> Option<&str> {
        self.spec.id.as_deref()
    }
    /// 0..1: fades in, holds, fades out over its last FADE_OUT seconds.
    pub fn opacity(&self, t: f64) -> f64 {
        let fade_in = ((t - self.start) / FADE_IN).clamp(0.0, 1.0);
        let fade_out = if self.kept() {
            1.0
        } else {
            ((self.until + FADE_OUT - t) / FADE_OUT).clamp(0.0, 1.0)
        };
        fade_in * fade_out
    }
    /// 0..1 of the stroke drawn so far (ink at an even pace, shapes ease out).
    pub fn progress(&self, t: f64) -> f64 {
        if self.draw_time <= 0.0 {
            return 1.0;
        }
        let u = ((t - self.start) / self.draw_time).clamp(0.0, 1.0);
        if self.spec.shape().is_ink() || self.spec.shape() == Shape::Stroke {
            u
        } else {
            1.0 - (1.0 - u).powi(3)
        }
    }
    pub fn gone(&self, t: f64) -> bool {
        t > self.until + FADE_OUT
    }
    /// The area the eraser and the password-field check look at.
    pub fn area(&self) -> Option<Rect> {
        self.place.as_ref().map(|p| {
            let a = [p.anchor.0 - 14.0, p.anchor.1 - 14.0, 28.0, 28.0];
            union(p.rect, a)
        })
    }
}

pub fn union(a: Rect, b: Rect) -> Rect {
    let (l, t) = (a[0].min(b[0]), a[1].min(b[1]));
    let (r, bt) = ((a[0] + a[2]).max(b[0] + b[2]), (a[1] + a[3]).max(b[1] + b[3]));
    [l, t, r - l, bt - t]
}

/// Every drawing on screen, with its limits: at most MAX_ON_SCREEN (the
/// oldest that is not kept goes first) and MAX_KEPT kept ones.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    pub items: Vec<Item>,
}

impl Board {
    pub fn kept(&self) -> usize {
        self.items.iter().filter(|i| i.kept()).count()
    }

    /// Add, or replace the drawing with the same @id.
    pub fn add(&mut self, item: Item) -> Result<(), String> {
        if let Some(name) = item.name()
            && let Some(i) = self.items.iter().position(|x| x.name() == Some(name))
        {
            if item.kept() && !self.items[i].kept() && self.kept() >= MAX_KEPT {
                return Err(format!("draw_limit: at most {MAX_KEPT} kept drawings"));
            }
            self.items[i] = item;
            return Ok(());
        }
        if item.kept() && self.kept() >= MAX_KEPT {
            return Err(format!(
                "draw_limit: at most {MAX_KEPT} kept drawings; erase some first"
            ));
        }
        while self.items.len() >= MAX_ON_SCREEN {
            let Some(i) = self.items.iter().position(|x| !x.kept()) else {
                return Err(format!("draw_limit: {MAX_ON_SCREEN} drawings on screen; clear first"));
            };
            self.items.remove(i);
        }
        self.items.push(item);
        Ok(())
    }

    pub fn erase_name(&mut self, name: &str) -> usize {
        let n = self.items.len();
        self.items.retain(|i| i.name() != Some(name));
        n - self.items.len()
    }

    /// The eraser: every drawing whose bounds touch `r` goes.
    pub fn erase_touching(&mut self, r: Rect) -> usize {
        let n = self.items.len();
        self.items.retain(|i| {
            let Some(p) = &i.place else { return true };
            !(intersects(inset(p.rect, -2.0, -2.0), r) || contains(r, p.anchor))
        });
        n - self.items.len()
    }

    pub fn clear(&mut self) -> usize {
        let n = self.items.len();
        self.items.clear();
        n
    }

    pub fn expire(&mut self, t: f64) {
        self.items.retain(|i| !i.gone(t));
    }

    /// Seconds until every drawing that fades is gone (kept ones are not counted).
    pub fn fading_left(&self, t: f64) -> f64 {
        self.items
            .iter()
            .filter(|i| !i.kept())
            .map(|i| i.until + FADE_OUT - t)
            .fold(0.0, f64::max)
    }
}

/// What the session asks the drawing layer to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Drawing {
    /// Show a drawing (replacing the one with the same @id).
    Show {
        spec: DrawSpec,
        place: Option<Placement>,
    },
    EraseId(String),
    EraseRect(Rect),
    Clear,
}

/// The default stroke width of a shape, in points.
pub fn line_width(spec: &DrawSpec) -> f64 {
    if let Some(w) = spec.width {
        return w as f64;
    }
    match spec.shape() {
        Shape::Marker => 16.0,
        Shape::Arrow | Shape::Stroke | Shape::Pen => 3.5,
        _ => 3.0,
    }
}

/// Default ink pace (points per second) when `speed=` is not given.
pub fn default_speed(shape: Shape) -> f64 {
    match shape {
        Shape::Marker => 900.0,
        Shape::Stroke => 1400.0,
        _ => 700.0,
    }
}

/// A small Markdown subset for the answer card: headings, paragraphs,
/// bullets, numbered steps, code blocks and rules. Inline markers (`**`,
/// backticks) are dropped: the overlay draws plain text.
#[derive(Debug, Clone, PartialEq)]
pub enum AnswerBlock {
    Heading(String),
    Paragraph(String),
    Bullet(String),
    Numbered(u32, String),
    Code(String),
    Rule,
}

fn plain_inline(s: &str) -> String {
    s.replace("**", "").replace("__", "").replace('`', "")
}

pub fn answer_blocks(text: &str) -> Vec<AnswerBlock> {
    let mut out = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut code: Option<Vec<String>> = None;
    fn flush(para: &mut Vec<String>, out: &mut Vec<AnswerBlock>) {
        if !para.is_empty() {
            out.push(AnswerBlock::Paragraph(plain_inline(&para.join(" "))));
            para.clear();
        }
    }
    for raw in text.replace("\r\n", "\n").split('\n') {
        let line = raw.trim();
        if line.starts_with("```") {
            match code.take() {
                Some(c) => out.push(AnswerBlock::Code(c.join("\n"))),
                None => {
                    flush(&mut para, &mut out);
                    code = Some(Vec::new());
                }
            }
            continue;
        }
        if let Some(c) = code.as_mut() {
            c.push(raw.to_string());
            continue;
        }
        if line.is_empty() {
            flush(&mut para, &mut out);
            continue;
        }
        let hashes = line.chars().take_while(|&c| c == '#').count();
        if (1..=3).contains(&hashes) && line[hashes..].starts_with(char::is_whitespace) {
            flush(&mut para, &mut out);
            out.push(AnswerBlock::Heading(plain_inline(line[hashes..].trim())));
        } else if line == "---" || line == "***" {
            flush(&mut para, &mut out);
            out.push(AnswerBlock::Rule);
        } else if let Some(rest) = ["- ", "* ", "• "].iter().find_map(|b| line.strip_prefix(b)) {
            flush(&mut para, &mut out);
            out.push(AnswerBlock::Bullet(plain_inline(rest.trim())));
        } else if let Some((n, rest)) = numbered(line) {
            flush(&mut para, &mut out);
            out.push(AnswerBlock::Numbered(n, plain_inline(rest)));
        } else {
            para.push(line.to_string());
        }
    }
    if let Some(c) = code {
        out.push(AnswerBlock::Code(c.join("\n")));
    }
    flush(&mut para, &mut out);
    out
}

fn numbered(line: &str) -> Option<(u32, &str)> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if !(1..=3).contains(&digits) {
        return None;
    }
    let rest = &line[digits..];
    let rest = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some((line[..digits].parse().ok()?, rest.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: &str) -> Result<DrawSpec, String> {
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        parse(Shape::from_verb(verb).expect("a draw verb"), rest)
    }

    #[test]
    fn shapes_parse_like_the_brain_sends_them() {
        let s = p(r#"box 10 20 30 40 "Save" @save color=red keep width=5"#).unwrap();
        assert_eq!(s.shape(), Shape::Box);
        assert_eq!(s.nums, vec![10, 20, 30, 40]);
        assert_eq!(s.text.as_deref(), Some("Save"));
        assert_eq!(s.id.as_deref(), Some("save"));
        assert_eq!(s.color.as_deref(), Some("red"));
        assert!(s.keep);
        assert_eq!(s.width, Some(5));

        let s = p("step 2 #7 \"Then here\" icon=star.fill").unwrap();
        assert_eq!((s.step, s.element), (Some(2), Some(7)));
        assert_eq!(s.icon.as_deref(), Some("star.fill"));

        let s = p("pen 10 10 5 0 0 5 speed=fast").unwrap();
        assert_eq!(s.speed, Some(1600));
        assert!(p("arrow 1 2 30 40 straight").unwrap().straight);
        assert_eq!(p("rect 1 2 3 4 blue").unwrap().color.as_deref(), Some("blue"));
        assert_eq!(
            p("box 1 2 3 4 color=#ff000080").unwrap().color.as_deref(),
            Some("#ff000080")
        );
        assert_eq!(p("erase @save").unwrap().id.as_deref(), Some("save"));
        assert_eq!(p("erase 1 2 3 4").unwrap().nums, vec![1, 2, 3, 4]);
        assert_eq!(p("clear").unwrap().shape(), Shape::Clear);
        assert_eq!(
            p(r#"card 5 5 "Line one\nLine two""#).unwrap().text.as_deref(),
            Some("Line one\nLine two")
        );
        assert_eq!(
            p(r#"answer "See [the docs](https://x.test) or <https://y.test>""#)
                .unwrap()
                .text
                .as_deref(),
            Some("See the docs or https://y.test")
        );
        assert_eq!(
            p("answer The menu is at the top").unwrap().text.as_deref(),
            Some("The menu is at the top")
        );
        assert_eq!(
            p(r#"label 1, 2, "  two   words ""#).unwrap().text.as_deref(),
            Some("two words")
        );
    }

    #[test]
    fn bad_lines_are_refused() {
        for bad in [
            "box 1 2 3",
            "box 1 2 0 4",
            "circle 1 2 0",
            "line 1 2 1 2",
            "label 1 2",
            "text #3 \"x\"",
            "line #3",
            "stroke 1 2",
            "pen 1 2",
            "step 0 1 2",
            "step 100 1 2",
            "erase @a color=red",
            "erase 1 2 3 4 @a",
            "erase",
            "box 1 2 3 4 color=#ff000010",
            "box 1 2 3 4 color=chartreuse",
            "box 1 2 3 4 width=30",
            "pen 1 2 3 4 speed=9000",
            "label 1 2 \"x\" icon=apple.logo",
            "box 1 2 3 4 icon=star",
            "line 1 2 3 4 \"no labels on lines\"",
            "box 1 2 3 4 @bad!id",
            "clear now",
            "label 1 2 \"unterminated",
        ] {
            assert!(p(bad).is_err(), "{bad} should be refused");
        }
        let long = format!("label 1 2 \"{}\"", "x".repeat(121));
        assert!(p(&long).is_err());
        let moves = format!("pen 1 1{}", " 1 0".repeat(65));
        assert!(p(&moves).is_err());
    }

    #[test]
    fn text_that_asks_for_a_secret_is_refused() {
        for t in [
            "Enter your password here",
            "Type the verification code",
            "what's your PIN?",
            "Please confirm the one-time code",
            "Share your passcodes",
        ] {
            assert!(asks_for_secret(t), "{t}");
            assert!(p(&format!("label 1 2 \"{t}\"")).is_err(), "{t}");
        }
        for t in [
            "Password field",
            "Click Save",
            "Enter the city. Your pin on the map",
            "typed pins",
        ] {
            assert!(!asks_for_secret(t), "{t}");
        }
    }

    fn map() -> Mapping {
        // A 1000x500 frame of a 2000x1000 region at (100, 50).
        Mapping {
            region: [100.0, 50.0, 2000.0, 1000.0],
            frame: [1000, 500],
        }
    }

    #[test]
    fn places_map_frame_pixels_to_the_screen() {
        let m = map();
        let at = |l: &str| place(&p(l).unwrap(), Some(&m), None, None, 1.0);
        let b = at("box 10 20 30 40").unwrap().unwrap();
        assert_eq!(b.rect, [120.0, 90.0, 60.0, 80.0]);
        let c = at("circle 10 20 5").unwrap().unwrap();
        assert_eq!(c.rect, [111.0, 81.0, 20.0, 20.0]);
        let a = at("arrow 0 0 999 499").unwrap().unwrap();
        assert_eq!(a.points, vec![(101.0, 51.0), (2099.0, 1049.0)]);
        let pen = at("pen 10 10 5 0 0 5").unwrap().unwrap();
        assert_eq!(pen.points.len(), 3);
        assert_eq!(pen.points[2], (131.0, 81.0));
        let l = at("label 10 10 \"x\"").unwrap().unwrap();
        assert_eq!(l.anchor, (121.0, 71.0));
        assert!(at("answer \"x\"").unwrap().is_none());
        // The far edge of a box is kept to the frame; points outside are refused.
        assert_eq!(at("box 990 490 50 50").unwrap().unwrap().rect[2], 20.0);
        for bad in [
            "circle 1000 10 5",
            "arrow 1 1 1 600",
            "pen 995 10 10 0",
            "label -1 0 \"x\"",
        ] {
            assert!(at(bad).is_err(), "{bad}");
        }
        assert!(place(&p("box 1 2 3 4").unwrap(), None, None, None, 1.0).is_err());
    }

    #[test]
    fn element_shapes_sit_on_the_element() {
        let el = [200.0, 200.0, 80.0, 20.0];
        let on = |l: &str| place(&p(l).unwrap(), None, Some(el), Some([0.0, 0.0, 1920.0, 1080.0]), 1.0);
        assert_eq!(on("box #1").unwrap().unwrap().rect, [196.0, 196.0, 88.0, 28.0]);
        let a = on("arrow #1").unwrap().unwrap();
        // From up-left, ending on the element's (inset) edge.
        assert!(a.points[0].0 < 200.0 && a.points[0].1 < 200.0, "{a:?}");
        assert!(contains(inset(el, -7.0, -7.0), a.points[1]));
        assert_eq!(on("step 1 #1").unwrap().unwrap().anchor, (196.0, 210.0));
        assert_eq!(on("card #1 \"x\"").unwrap().unwrap().anchor, (292.0, 200.0));
        // Near the top-left corner of the display, the arrow comes from below-right.
        let corner = place(
            &p("arrow #1").unwrap(),
            None,
            Some([5.0, 5.0, 20.0, 10.0]),
            Some([0.0, 0.0, 800.0, 600.0]),
            1.0,
        )
        .unwrap()
        .unwrap();
        assert!(corner.points[0].0 > 25.0 && corner.points[0].1 > 15.0);
    }

    #[test]
    fn the_board_keeps_its_limits() {
        let item = |k: u64, l: &str, t: f64| Item::new(k, p(l).unwrap(), None, t, 0.45, LIFE);
        let mut b = Board::default();
        b.add(item(1, "box 1 2 3 4 @a", 0.0)).unwrap();
        b.add(item(2, "box 5 6 7 8 @a color=red", 0.0)).unwrap();
        assert_eq!(b.items.len(), 1);
        assert_eq!(b.items[0].key, 2);
        for k in 0..MAX_KEPT as u64 {
            b.add(item(10 + k, "box 1 2 3 4 keep", 0.0)).unwrap();
        }
        assert!(
            b.add(item(99, "box 1 2 3 4 keep", 0.0))
                .unwrap_err()
                .starts_with("draw_limit")
        );
        for k in 0..40 {
            b.add(item(100 + k, "circle 1 2 3", 0.0)).unwrap();
        }
        assert_eq!(b.items.len(), MAX_ON_SCREEN);
        assert_eq!(b.kept(), MAX_KEPT);
        b.expire(LIFE + 0.45 + FADE_OUT + 0.1);
        assert_eq!(b.items.len(), MAX_KEPT);
        assert_eq!(b.clear(), MAX_KEPT);

        let i = item(1, "box 1 2 3 4", 1.0);
        assert_eq!(i.opacity(1.0), 0.0);
        assert_eq!(i.opacity(2.0), 1.0);
        assert!(i.opacity(1.0 + 0.45 + LIFE + 0.4) < 1.0);
        assert!(i.gone(1.0 + 0.45 + LIFE + FADE_OUT + 0.01));
        assert_eq!(item(1, "box 1 2 3 4 keep", 0.0).opacity(1e9), 1.0);
    }

    #[test]
    fn the_eraser_takes_what_it_touches() {
        let at = |l: &str| {
            Item::new(
                0,
                p(l).unwrap(),
                place(&p(l).unwrap(), Some(&map()), None, None, 1.0).unwrap(),
                0.0,
                0.0,
                LIFE,
            )
        };
        let mut b = Board::default();
        b.add(at("box 10 10 10 10 @a")).unwrap();
        b.add(at("box 400 400 10 10 @b")).unwrap();
        assert_eq!(b.erase_touching([120.0, 70.0, 5.0, 5.0]), 1);
        assert_eq!(b.items[0].name(), Some("b"));
        assert_eq!(b.erase_name("b"), 1);
        assert!(b.items.is_empty());
    }

    #[test]
    fn geometry_helpers() {
        assert_eq!(arrow_control((0.0, 0.0), (100.0, 0.0), true), None);
        let c = arrow_control((0.0, 0.0), (100.0, 0.0), false).unwrap();
        assert!(c.1 < 0.0, "bends up the screen: {c:?}");
        assert_eq!(arrow_path((0.0, 0.0), (100.0, 0.0), false).len(), 25);
        let pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        assert_eq!(length(&pts), 20.0);
        assert_eq!(trim(&pts, 0.5).last(), Some(&(10.0, 0.0)));
        assert_eq!(smooth(&pts, 4).len(), 9);
        assert_eq!(ink_duration(&pts, 1.0), 6.0);
        assert_eq!(rgba(Some("red")), Some((0xFF3B30, 1.0)));
        assert_eq!(rgba(Some("#11223310")), Some((0x112233, 0x40 as f64 / 255.0)));
        assert_eq!(rgba(Some("nope")), None);
    }

    #[test]
    fn answer_markdown_blocks() {
        let b = answer_blocks("## Search\n1. Type **here**\n- one\n\nplain `x`\n```\ncode\n```\n---");
        assert_eq!(
            b,
            vec![
                AnswerBlock::Heading("Search".into()),
                AnswerBlock::Numbered(1, "Type here".into()),
                AnswerBlock::Bullet("one".into()),
                AnswerBlock::Paragraph("plain x".into()),
                AnswerBlock::Code("code".into()),
                AnswerBlock::Rule,
            ]
        );
    }
}
