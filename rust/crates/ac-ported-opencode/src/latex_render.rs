//! Pure-Rust port of OpenCode's LaTeX math parser, 2D Unicode layout engine,
//! single-row inline math renderer, and pure-Rust SVG renderer.
//!
//! Zero extra dependencies beyond `std`: includes self-contained pure-Rust
//! UAX #29 grapheme segmentation and Unicode cell-width calculation.

#![forbid(unsafe_code)]

use std::fmt::Write as _;

pub use layout::{Cell, Layout, Options, Style, cell_width};
pub use parse::{Mode, ParseError};

/// Maximum input length in UTF-8 bytes.
pub const MAX_SOURCE_BYTES: usize = 4096;

/// 8-bit sRGBA color value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn to_css(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            let alpha = f64::from(self.a) / 255.0;
            format!("rgba({},{},{},{alpha:.3})", self.r, self.g, self.b)
        }
    }
}

/// Foreground color for a styled math span: either a semantic token or an explicit RGB color.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TextColor {
    Token(&'static str),
    Rgba(Rgba),
}

/// One styled run inside a rendered math line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub fg: Option<TextColor>,
    pub bold: bool,
    pub italic: bool,
    pub dim: bool,
}

/// One horizontal row of styled math spans.
pub type StyledLine = Vec<StyledSpan>;

/// Typography and color options for pure-Rust SVG rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgOptions {
    pub display: bool,
    pub compact_scripts: bool,
    pub font_family: String,
    pub font_size: f64,
    pub cell_width: f64,
    pub cell_height: f64,
    pub padding_x: f64,
    pub padding_y: f64,
    pub text_color: Rgba,
    pub muted_color: Rgba,
    pub background: Option<Rgba>,
    pub border_radius: f64,
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            display: true,
            compact_scripts: true,
            font_family: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace"
                .to_string(),
            font_size: 15.0,
            cell_width: 9.0,
            cell_height: 20.0,
            padding_x: 14.0,
            padding_y: 12.0,
            text_color: Rgba::rgb(0xee, 0xee, 0xee),
            muted_color: Rgba::rgb(0x9a, 0x9a, 0x9a),
            background: Some(Rgba::rgb(0x10, 0x10, 0x10)),
            border_radius: 6.0,
        }
    }
}

/// Renders a single inline row, inheriting surrounding color except for `\textcolor`.
/// Returns `None` on invalid or non-inlineable TeX.
pub fn inline_line(tex: &str) -> Option<StyledLine> {
    styled_lines(&inline::render(tex).ok()?, true)
        .into_iter()
        .next()
}

/// Lays out display math in strict mode.
pub fn render(source: &str) -> Result<Layout, ParseError> {
    render_with(source, &Options::default())
}

/// Lays out math with custom layout options in strict mode.
pub fn render_with(source: &str, options: &Options) -> Result<Layout, ParseError> {
    render_mode(source, options, Mode::default())
}

/// Lays out a formula in `mode`. Empty, oversized, and invisible formulas are errors.
pub fn render_mode(source: &str, options: &Options, mode: Mode) -> Result<Layout, ParseError> {
    check_source(source)?;
    let layout = layout::layout(&parse::parse_with(source, mode)?, options)
        .ok_or_else(|| fail(format!("LaTeX layout exceeds the {}-cell limit", layout::BLOCK_CELLS)))?;
    if layout
        .cells
        .iter()
        .flatten()
        .flatten()
        .all(|cell| cell.text.trim().is_empty())
    {
        return Err(fail("LaTeX formula draws nothing".into()));
    }
    Ok(layout)
}

/// Renders display LaTeX directly into a 2D Unicode string.
pub fn render_latex_unicode(source: &str) -> Result<String, ParseError> {
    Ok(render(source)?.to_string())
}

/// Renders inline LaTeX directly into a single-row Unicode string.
pub fn render_latex_inline(source: &str) -> Result<String, ParseError> {
    Ok(inline::render(source)?.to_string())
}

/// Converts a laid-out `Layout` into styled spans per row.
/// Inline spans inherit surrounding text color unless `\textcolor` is set.
pub fn styled_lines(layout: &Layout, inline: bool) -> Vec<StyledLine> {
    layout
        .cells
        .iter()
        .map(|row| {
            let mut line = StyledLine::new();
            let mut column = 0;
            while column < row.len() {
                let cell = row[column].as_ref();
                let ch = cell.map_or(" ", |cell| cell.text.as_str());
                let style = cell.map(|cell| &cell.style);
                let structural = ch.chars().count() == 1
                    && ch.chars().next().is_some_and(|c| {
                        "()[]{}|\u{221a}".contains(c)
                            || ('\u{239b}'..='\u{23ad}').contains(&c)
                            || ('\u{2500}'..='\u{257f}').contains(&c)
                    });
                let named = style.and_then(|style| color(style.color.as_deref()?));
                let theme = (!inline).then_some(if structural {
                    TextColor::Token("text.muted")
                } else {
                    TextColor::Token("text.base")
                });
                let span = StyledSpan {
                    text: String::new(),
                    fg: named.or(theme),
                    bold: style.is_some_and(|style| style.bold)
                        || ["=", "<", ">", "≠", "≡", "≤", "≥", "≈"].contains(&ch),
                    italic: style.is_some_and(|style| style.italic),
                    dim: style.is_some_and(|style| style.dim),
                };
                push_span(&mut line, ch, span);
                column += layout::cell_width(ch).max(1) as usize;
            }
            line
        })
        .collect()
}

/// Renders display LaTeX into a self-contained deterministic `<svg>` document.
pub fn render_latex_svg(source: &str) -> Result<String, ParseError> {
    render_latex_svg_with(source, &SvgOptions::default())
}

/// Renders LaTeX into a self-contained deterministic `<svg>` document with custom options.
pub fn render_latex_svg_with(source: &str, options: &SvgOptions) -> Result<String, ParseError> {
    let layout = if options.display {
        render_with(
            source,
            &Options {
                display: true,
                compact_scripts: options.compact_scripts,
                inline: false,
                ..Options::default()
            },
        )?
    } else {
        inline::render(source)?
    };
    Ok(layout_to_svg(&layout, options))
}

/// Converts a laid-out `Layout` directly to SVG.
pub fn layout_to_svg(layout: &Layout, options: &SvgOptions) -> String {
    let lines = styled_lines(layout, !options.display);
    let cols = layout.width.max(1);
    let rows = layout.height.max(1);
    let width = (cols as f64) * options.cell_width + options.padding_x * 2.0;
    let height = (rows as f64) * options.cell_height + options.padding_y * 2.0;
    let baseline_offset = options.cell_height * 0.78;

    let mut svg = String::with_capacity(rows * 140 + 384);
    let mode_str = if options.display { "display" } else { "inline" };
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.1} {height:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" role=\"img\" data-latex-mode=\"{mode_str}\">"
    );

    if let Some(bg) = options.background {
        let _ = write!(
            svg,
            "<rect x=\"0\" y=\"0\" width=\"{width:.1}\" height=\"{height:.1}\" rx=\"{:.1}\" fill=\"{}\"/>",
            options.border_radius,
            bg.to_css()
        );
    }

    let mut font_escaped = String::new();
    escape_xml(&options.font_family, &mut font_escaped);
    let _ = write!(
        svg,
        "<g font-family=\"{font_escaped}\" font-size=\"{:.1}\" xml:space=\"preserve\">",
        options.font_size
    );

    for (row_idx, row) in lines.iter().enumerate() {
        let y = options.padding_y + (row_idx as f64) * options.cell_height + baseline_offset;
        let mut col = 0i32;
        for span in row {
            let span_cols = unicode_width::str_width(&span.text) as i32;
            if !span.text.trim().is_empty() {
                let x = options.padding_x + f64::from(col) * options.cell_width;
                let fill = match &span.fg {
                    Some(TextColor::Rgba(rgba)) => rgba.to_css(),
                    Some(TextColor::Token("text.muted")) => options.muted_color.to_css(),
                    _ => options.text_color.to_css(),
                };
                let _ = write!(svg, "<text x=\"{x:.1}\" y=\"{y:.1}\" fill=\"{fill}\"");
                if span.bold {
                    svg.push_str(" font-weight=\"700\"");
                }
                if span.italic {
                    svg.push_str(" font-style=\"italic\"");
                }
                if span.dim {
                    svg.push_str(" opacity=\"0.65\"");
                }
                svg.push('>');
                escape_xml(&span.text, &mut svg);
                svg.push_str("</text>");
            }
            col += span_cols;
        }
    }

    svg.push_str("</g></svg>");
    svg
}

fn escape_xml(input: &str, out: &mut String) {
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
}

fn push_span(line: &mut StyledLine, text: &str, span: StyledSpan) {
    let same = |last: &&mut StyledSpan| {
        (&last.fg, last.bold, last.italic, last.dim) == (&span.fg, span.bold, span.italic, span.dim)
    };
    if let Some(last) = line.last_mut().filter(same) {
        last.text.push_str(text);
        return;
    }
    line.push(StyledSpan {
        text: text.to_owned(),
        ..span
    });
}

/// Parses a `\textcolor` color name: `#rgb`, `#rrggbb`, or an xcolor base color.
pub fn color(name: &str) -> Option<TextColor> {
    let name = name.trim();
    if let Some(hex) = name.strip_prefix('#') {
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).map(|d| d as u8))
            .collect::<Option<_>>()?;
        let [r, g, b] = match digits[..] {
            [r, g, b] => [r * 17, g * 17, b * 17],
            [r1, r2, g1, g2, b1, b2] => [r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2],
            _ => return None,
        };
        return Some(TextColor::Rgba(Rgba::new(r, g, b, 255)));
    }
    let [r, g, b] = match name.to_ascii_lowercase().as_str() {
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "cyan" => [0, 255, 255],
        "magenta" => [255, 0, 255],
        "yellow" => [255, 255, 0],
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "gray" | "grey" => [128, 128, 128],
        "darkgray" => [64, 64, 64],
        "lightgray" => [191, 191, 191],
        "brown" => [191, 128, 64],
        "lime" => [191, 255, 0],
        "olive" => [128, 128, 0],
        "orange" => [255, 128, 0],
        "pink" => [255, 191, 191],
        "purple" => [191, 0, 64],
        "teal" => [0, 128, 128],
        "violet" => [128, 0, 128],
        _ => return None,
    };
    Some(TextColor::Rgba(Rgba::new(r, g, b, 255)))
}

fn check_source(source: &str) -> Result<(), ParseError> {
    if source.is_empty() || source.len() > MAX_SOURCE_BYTES {
        return Err(fail(format!(
            "LaTeX source must be between 1 and {MAX_SOURCE_BYTES} UTF-8 bytes"
        )));
    }
    Ok(())
}

fn fail(message: String) -> ParseError {
    ParseError {
        message,
        position: 0,
    }
}

mod grapheme {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Cr,
        Lf,
        Control,
        Extend,
        Zwj,
        RegionalIndicator,
        HangulL,
        HangulV,
        HangulT,
        HangulLV,
        HangulLVT,
        SpacingMark,
        Other,
    }

    fn classify(c: char) -> Kind {
        let u = u32::from(c);
        match u {
            0x000D => Kind::Cr,
            0x000A => Kind::Lf,
            0x200D => Kind::Zwj,
            0x1F1E6..=0x1F1FF => Kind::RegionalIndicator,
            0x0000..=0x0009
            | 0x000B..=0x000C
            | 0x000E..=0x001F
            | 0x007F..=0x009F
            | 0x00AD
            | 0x061C
            | 0x200B
            | 0x200E..=0x200F
            | 0x2028..=0x202E
            | 0x2060..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB => Kind::Control,
            0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0711
            | 0x0730..=0x074A
            | 0x0900..=0x0902
            | 0x093C
            | 0x0941..=0x0948
            | 0x094D
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200C
            | 0x20D0..=0x20FF
            | 0x302A..=0x302F
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xFF9E..=0xFF9F
            | 0x1D167..=0x1D169
            | 0x1D17B..=0x1D182
            | 0x1D185..=0x1D18B
            | 0x1D1AA..=0x1D1AD
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF => Kind::Extend,
            0x0903 | 0x093E..=0x0940 | 0x0949..=0x094C => Kind::SpacingMark,
            0x1100..=0x115F | 0xA960..=0xA97C => Kind::HangulL,
            0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => Kind::HangulV,
            0x11A8..=0x11FF | 0xD7CB..=0xD7FB => Kind::HangulT,
            0xAC00..=0xD7A3 => {
                if (u - 0xAC00) % 28 == 0 {
                    Kind::HangulLV
                } else {
                    Kind::HangulLVT
                }
            }
            _ => Kind::Other,
        }
    }

    pub struct Graphemes<'a> {
        text: &'a str,
        offset: usize,
    }

    impl<'a> Iterator for Graphemes<'a> {
        type Item = &'a str;

        fn next(&mut self) -> Option<Self::Item> {
            if self.offset >= self.text.len() {
                return None;
            }
            let start = self.offset;
            let rest = &self.text[start..];
            let mut iter = rest.char_indices();
            let (_, first_ch) = iter.next()?;
            let mut prev = classify(first_ch);
            let mut end = first_ch.len_utf8();
            let mut ri_count = usize::from(prev == Kind::RegionalIndicator);

            for (rel_idx, ch) in iter {
                let next = classify(ch);
                let join = match (prev, next) {
                    (Kind::Cr, Kind::Lf) => true,
                    (Kind::Cr | Kind::Lf | Kind::Control, _)
                    | (_, Kind::Cr | Kind::Lf | Kind::Control) => false,
                    (_, Kind::Extend | Kind::Zwj | Kind::SpacingMark) => true,
                    (Kind::Zwj, _) => true,
                    (Kind::RegionalIndicator, Kind::RegionalIndicator) => ri_count % 2 == 1,
                    (
                        Kind::HangulL,
                        Kind::HangulL | Kind::HangulV | Kind::HangulLV | Kind::HangulLVT,
                    ) => true,
                    (Kind::HangulLV | Kind::HangulV, Kind::HangulV | Kind::HangulT) => true,
                    (Kind::HangulLVT | Kind::HangulT, Kind::HangulT) => true,
                    _ => false,
                };
                if !join {
                    break;
                }
                if next == Kind::RegionalIndicator {
                    ri_count += 1;
                } else {
                    ri_count = 0;
                }
                prev = next;
                end = rel_idx + ch.len_utf8();
            }

            self.offset = start + end;
            Some(&self.text[start..self.offset])
        }
    }

    pub fn graphemes(text: &str) -> Graphemes<'_> {
        Graphemes { text, offset: 0 }
    }
}

mod unicode_width {
    fn is_zero_width(c: char) -> bool {
        let u = u32::from(c);
        matches!(
            u,
            0x0000..=0x001F
                | 0x007F..=0x009F
                | 0x00AD
                | 0x0300..=0x036F
                | 0x0483..=0x0489
                | 0x0591..=0x05BD
                | 0x05BF
                | 0x05C1..=0x05C2
                | 0x05C4..=0x05C5
                | 0x05C7
                | 0x0610..=0x061A
                | 0x061C
                | 0x064B..=0x065F
                | 0x0670
                | 0x06D6..=0x06DC
                | 0x06DF..=0x06E4
                | 0x06E7..=0x06E8
                | 0x06EA..=0x06ED
                | 0x0711
                | 0x0730..=0x074A
                | 0x1160..=0x11FF
                | 0x1AB0..=0x1AFF
                | 0x1DC0..=0x1DFF
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x206F
                | 0x20D0..=0x20FF
                | 0x302A..=0x302F
                | 0x3099..=0x309A
                | 0xFE00..=0xFE0F
                | 0xFE20..=0xFE2F
                | 0xFEFF
                | 0x1D167..=0x1D169
                | 0x1D17B..=0x1D182
                | 0x1D185..=0x1D18B
                | 0x1D1AA..=0x1D1AD
                | 0x1F3FB..=0x1F3FF
                | 0xE0000..=0xE01EF
        )
    }

    fn is_wide(c: char) -> bool {
        let u = u32::from(c);
        matches!(
            u,
            0x1100..=0x115F
                | 0x231A..=0x231B
                | 0x2329..=0x232A
                | 0x23E9..=0x23EC
                | 0x23F0
                | 0x23F3
                | 0x25FD..=0x25FE
                | 0x2614..=0x2615
                | 0x2648..=0x2653
                | 0x267F
                | 0x2693
                | 0x26A1
                | 0x26AA..=0x26AB
                | 0x26BD..=0x26BE
                | 0x26C4..=0x26C5
                | 0x26CE
                | 0x26D4
                | 0x26EA
                | 0x26F2..=0x26F3
                | 0x26F5
                | 0x26FA
                | 0x26FD
                | 0x2705
                | 0x270A..=0x270B
                | 0x2728
                | 0x274C
                | 0x274E
                | 0x2753..=0x2755
                | 0x2757
                | 0x2795..=0x2797
                | 0x27B0
                | 0x27BF
                | 0x2B1B..=0x2B1C
                | 0x2B50
                | 0x2B55
                | 0x2E80..=0x303E
                | 0x3041..=0x33FF
                | 0x3400..=0x4DBF
                | 0x4E00..=0xA4CF
                | 0xA960..=0xA97C
                | 0xAC00..=0xD7A3
                | 0xF900..=0xFAFF
                | 0xFE10..=0xFE19
                | 0xFE30..=0xFE6F
                | 0xFF01..=0xFF60
                | 0xFFE0..=0xFFE6
                | 0x1F004
                | 0x1F0CF
                | 0x1F18E
                | 0x1F191..=0x1F19A
                | 0x1F1E6..=0x1F1FF
                | 0x1F200..=0x1F2FF
                | 0x1F300..=0x1F64F
                | 0x1F680..=0x1F6FF
                | 0x1F900..=0x1FAFF
                | 0x20000..=0x3FFFD
        )
    }

    pub fn str_width(s: &str) -> usize {
        if s.is_ascii() {
            return s.bytes().filter(|b| (0x20..0x7f).contains(b)).count();
        }
        let mut total = 0usize;
        for g in super::grapheme::graphemes(s) {
            let mut chars = g.chars();
            let Some(first) = chars.next() else { continue };
            if is_zero_width(first) {
                continue;
            }
            let rest = chars.as_str();
            let has_vs16 = rest.contains('\u{fe0f}');
            let has_keycap = rest.contains('\u{20e3}');
            let wide = is_wide(first) || has_vs16 || has_keycap;
            total += if wide { 2 } else { 1 };
        }
        total
    }
}
mod symbols {
//! TeX command names, glyphs and spacing roles.

use super::parse::Role;

/// Looks up a symbol and its spacing role.
pub fn symbol(command: &str) -> Option<(&'static str, Role)> {
    let role = |table: &[(&str, &'static str)], role: Role| {
        table.iter().find(|(name, _)| *name == command).map(|(_, value)| (*value, role))
    };
    role(ORDINARY, Role::Ordinary)
        .or_else(|| role(BINARY, Role::Binary))
        .or_else(|| role(RELATION, Role::Relation))
        .or_else(|| role(ARROWS, Role::Relation))
        .or_else(|| role(PUNCTUATION, Role::Punctuation))
}

pub fn large_operator(command: &str) -> Option<&'static str> {
    lookup(LARGE_OPERATORS, command)
}

pub fn is_named_operator(command: &str) -> bool {
    NAMED_OPERATORS.contains(&command)
}

/// Looks up a delimiter glyph.
pub fn delimiter(name: &str) -> Option<&'static str> {
    lookup(DELIMITERS, name)
}

/// Width of a spacing command in cells.
pub fn spacing(command: &str) -> Option<usize> {
    SPACING.iter().find(|(name, _)| *name == command).map(|(_, width)| *width)
}

fn lookup(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    table.iter().find(|(key, _)| *key == name).map(|(_, value)| *value)
}

const ORDINARY: &[(&str, &str)] = &[
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ϵ"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("vartheta", "ϑ"),
    ("iota", "ι"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("omicron", "ο"),
    ("pi", "π"),
    ("varpi", "ϖ"),
    ("rho", "ρ"),
    ("varrho", "ϱ"),
    ("sigma", "σ"),
    ("varsigma", "ς"),
    ("tau", "τ"),
    ("upsilon", "υ"),
    ("phi", "ϕ"),
    ("varphi", "φ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Theta", "Θ"),
    ("Lambda", "Λ"),
    ("Xi", "Ξ"),
    ("Pi", "Π"),
    ("Sigma", "Σ"),
    ("Upsilon", "Υ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
    ("infty", "∞"),
    ("ell", "ℓ"),
    ("hbar", "ℏ"),
    ("imath", "ı"),
    ("jmath", "ȷ"),
    ("Re", "ℜ"),
    ("Im", "ℑ"),
    ("aleph", "ℵ"),
    ("beth", "ℶ"),
    ("gimel", "ℷ"),
    ("daleth", "ℸ"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("angle", "∠"),
    ("measuredangle", "∡"),
    ("triangle", "△"),
    ("square", "□"),
    ("lozenge", "◊"),
    ("top", "⊤"),
    ("bot", "⊥"),
    ("emptyset", "∅"),
    ("varnothing", "∅"),
    ("forall", "∀"),
    ("exists", "∃"),
    ("nexists", "∄"),
    ("neg", "¬"),
    ("lnot", "¬"),
    ("prime", "′"),
    ("degree", "°"),
    ("backprime", "‵"),
    ("clubsuit", "♣"),
    ("diamondsuit", "♢"),
    ("heartsuit", "♡"),
    ("spadesuit", "♠"),
    ("checkmark", "✓"),
];

const BINARY: &[(&str, &str)] = &[
    ("pm", "±"),
    ("mp", "∓"),
    ("times", "×"),
    ("div", "÷"),
    ("cdot", "·"),
    ("ast", "∗"),
    ("star", "⋆"),
    ("circ", "∘"),
    ("bullet", "•"),
    ("oplus", "⊕"),
    ("ominus", "⊖"),
    ("otimes", "⊗"),
    ("oslash", "⊘"),
    ("odot", "⊙"),
    ("cap", "∩"),
    ("cup", "∪"),
    ("uplus", "⊎"),
    ("sqcap", "⊓"),
    ("sqcup", "⊔"),
    ("vee", "∨"),
    ("lor", "∨"),
    ("wedge", "∧"),
    ("land", "∧"),
    ("setminus", "∖"),
    ("wr", "≀"),
    ("diamond", "⋄"),
    ("bigtriangleup", "△"),
    ("bigtriangledown", "▽"),
    ("triangleleft", "◁"),
    ("triangleright", "▷"),
];

const RELATION: &[(&str, &str)] = &[
    ("equals", "="),
    ("neq", "≠"),
    ("ne", "≠"),
    ("equiv", "≡"),
    ("approx", "≈"),
    ("sim", "∼"),
    ("simeq", "≃"),
    ("cong", "≅"),
    ("asymp", "≍"),
    ("propto", "∝"),
    ("lt", "<"),
    ("gt", ">"),
    ("le", "≤"),
    ("leq", "≤"),
    ("ge", "≥"),
    ("geq", "≥"),
    ("ll", "≪"),
    ("gg", "≫"),
    ("prec", "≺"),
    ("succ", "≻"),
    ("preceq", "⪯"),
    ("succeq", "⪰"),
    ("subset", "⊂"),
    ("supset", "⊃"),
    ("subseteq", "⊆"),
    ("supseteq", "⊇"),
    ("sqsubset", "⊏"),
    ("sqsupset", "⊐"),
    ("sqsubseteq", "⊑"),
    ("sqsupseteq", "⊒"),
    ("in", "∈"),
    ("ni", "∋"),
    ("notin", "∉"),
    ("owns", "∋"),
    ("vdash", "⊢"),
    ("dashv", "⊣"),
    ("models", "⊨"),
    ("mid", "∣"),
    ("parallel", "∥"),
    ("perp", "⊥"),
    ("smile", "⌣"),
    ("frown", "⌢"),
];

const ARROWS: &[(&str, &str)] = &[
    ("leftarrow", "←"),
    ("gets", "←"),
    ("rightarrow", "→"),
    ("to", "→"),
    ("leftrightarrow", "↔"),
    ("Leftarrow", "⇐"),
    ("Rightarrow", "⇒"),
    ("Leftrightarrow", "⇔"),
    ("mapsto", "↦"),
    ("hookleftarrow", "↩"),
    ("hookrightarrow", "↪"),
    ("leftharpoonup", "↼"),
    ("leftharpoondown", "↽"),
    ("rightharpoonup", "⇀"),
    ("rightharpoondown", "⇁"),
    ("rightleftharpoons", "⇌"),
    ("longleftarrow", "⟵"),
    ("longrightarrow", "⟶"),
    ("longleftrightarrow", "⟷"),
    ("Longleftarrow", "⟸"),
    ("Longrightarrow", "⟹"),
    ("Longleftrightarrow", "⟺"),
    ("longmapsto", "⟼"),
    ("uparrow", "↑"),
    ("downarrow", "↓"),
    ("updownarrow", "↕"),
    ("Uparrow", "⇑"),
    ("Downarrow", "⇓"),
    ("Updownarrow", "⇕"),
    ("nearrow", "↗"),
    ("searrow", "↘"),
    ("swarrow", "↙"),
    ("nwarrow", "↖"),
];

const PUNCTUATION: &[(&str, &str)] =
    &[("cdots", "⋯"), ("ldots", "…"), ("dots", "…"), ("vdots", "⋮"), ("ddots", "⋱"), ("colon", ":")];

const LARGE_OPERATORS: &[(&str, &str)] = &[
    ("sum", "∑"),
    ("prod", "∏"),
    ("coprod", "∐"),
    ("int", "∫"),
    ("iint", "∬"),
    ("iiint", "∭"),
    ("oint", "∮"),
    ("bigcap", "⋂"),
    ("bigcup", "⋃"),
    ("bigvee", "⋁"),
    ("bigwedge", "⋀"),
    ("bigoplus", "⨁"),
    ("bigotimes", "⨂"),
    ("bigodot", "⨀"),
];

const NAMED_OPERATORS: &[&str] = &[
    "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc", "deg", "det", "dim", "exp", "gcd", "hom",
    "inf", "ker", "lg", "lim", "liminf", "limsup", "ln", "log", "max", "min", "mod", "Pr", "sec", "sin", "sinh", "sup",
    "tan", "tanh",
];

const DELIMITERS: &[(&str, &str)] = &[
    ("(", "("),
    (")", ")"),
    ("[", "["),
    ("]", "]"),
    ("\\{", "{"),
    ("\\}", "}"),
    ("{", "{"),
    ("}", "}"),
    ("|", "│"),
    ("\\|", "║"),
    ("vert", "│"),
    ("Vert", "║"),
    ("lvert", "│"),
    ("rvert", "│"),
    ("lVert", "║"),
    ("rVert", "║"),
    ("lbrace", "{"),
    ("rbrace", "}"),
    ("langle", "⟨"),
    ("rangle", "⟩"),
    ("lfloor", "⌊"),
    ("rfloor", "⌋"),
    ("lceil", "⌈"),
    ("rceil", "⌉"),
    ("/", "/"),
    ("<", "<"),
    (">", ">"),
    (".", ""),
];

const SPACING: &[(&str, usize)] = &[
    // `\ ` is the LaTeX control space: a backslash followed by a literal space, tab, CR, or LF.
    (" ", 1),
    ("\t", 1),
    ("\r", 1),
    ("\n", 1),
    (",", 0),
    (":", 1),
    (";", 1),
    ("!", 0),
    ("quad", 2),
    ("qquad", 4),
    ("enspace", 1),
    ("thinspace", 0),
];

}

pub mod parse {
//! Parses TeX math into a layout tree, optionally accepting an incomplete streaming prefix.


use super::symbols;

/// Maximum input length in characters.
const MAX_SOURCE_LENGTH: usize = 100_000;
/// Maximum depth of nested braces and constructs.
const MAX_DEPTH: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Ordinary,
    Binary,
    Relation,
    Operator,
    Punctuation,
    Opening,
    Closing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Normal,
    Bold,
    Italic,
    Sans,
    Monospace,
    DoubleStruck,
    Script,
    Fraktur,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    Matrix,
    Pmatrix,
    Bmatrix,
    BigBmatrix,
    Vmatrix,
    BigVmatrix,
    Cases,
    Aligned,
    Align,
    Gathered,
    Gather,
    Smallmatrix,
    Array,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Hat,
    Widehat,
    Bar,
    Overline,
    Underline,
    Vec,
    Tilde,
    Dot,
    Ddot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

/// Where an operator places its scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limits {
    /// Beside it: `\int`, `\sin`, `\nolimits`.
    Never,
    /// Above and below in display math, beside it inline: `\sum`, `\lim`.
    Display,
    /// Above and below: `\limits`, `\operatorname*`.
    Always,
}

/// Parser options for unsupported commands and streaming input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mode {
    /// Treat unsupported commands and delimiters as literal text.
    pub permissive: bool,
    /// Fill a missing operand at end of input with `□`. Earlier syntax errors still fail.
    pub incomplete: bool,
}

/// What an incomplete formula shows for a missing part.
pub const PLACEHOLDER: &str = "\u{25a1}";

/// A parsed formula.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Row(Vec<Node>),
    Symbol { value: String, role: Option<Role> },
    Text(String),
    Space(usize),
    Fraction { numerator: Box<Node>, denominator: Box<Node>, bar: bool, align: Option<Align> },
    Root { body: Box<Node>, index: Option<Box<Node>> },
    Scripts { base: Box<Node>, superscript: Option<Box<Node>>, subscript: Option<Box<Node>> },
    Delimited { left: String, body: Box<Node>, right: String },
    Matrix { rows: Vec<Vec<Node>>, environment: Environment, columns: Option<String> },
    Brace { body: Box<Node>, over: bool },
    Accent { accent: Accent, body: Box<Node> },
    Variant { variant: Variant, body: Box<Node> },
    Operator { value: String, limits: Limits },
    OverUnder { base: Box<Node>, over: Option<Box<Node>>, under: Option<Box<Node>> },
    Color { color: String, body: Box<Node> },
}

/// An error parsing or laying out a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    /// The offset in characters.
    pub position: usize,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at offset {}", self.message, self.position)
    }
}

impl std::error::Error for ParseError {}

type Result<T> = std::result::Result<T, ParseError>;

/// Parses a whole formula strictly, the plugin's mode.
pub fn parse(source: &str) -> Result<Node> {
    parse_with(source, Mode::default())
}

pub fn parse_with(source: &str, mode: Mode) -> Result<Node> {
    let source: Vec<char> = source.chars().collect();
    if source.len() > MAX_SOURCE_LENGTH {
        return Err(ParseError {
            message: format!("LaTeX source exceeds the {MAX_SOURCE_LENGTH}-character limit"),
            position: MAX_SOURCE_LENGTH,
        });
    }
    check_nesting(&source)?;
    let mut parser = Parser { boundaries: boundaries(&source), source, position: 0, depth: 0, mode };
    let body = parser.row(&|_| false)?;
    parser.skip_whitespace();
    if parser.peek() == Some('}') {
        return parser.fail("Unexpected closing group".into());
    }
    if !parser.done() {
        return parser.fail(format!("Unexpected \"{}\"", parser.peek_str()));
    }
    Ok(row(body))
}

/// Whether each character starts a grapheme, and the end: a literal is the rest of its grapheme.
fn boundaries(source: &[char]) -> Vec<bool> {
    let text: String = source.iter().collect();
    let mut starts = vec![false; source.len() + 1];
    let mut index = 0;
    for grapheme in super::grapheme::graphemes(&text) {
        starts[index] = true;
        index += grapheme.chars().count();
    }
    starts[source.len()] = true;
    starts
}

fn check_nesting(source: &[char]) -> Result<()> {
    let mut depth = 0usize;
    let mut slashes = 0usize;
    for (index, &char) in source.iter().enumerate() {
        if char == '\\' {
            slashes += 1;
            continue;
        }
        let escaped = slashes % 2 == 1;
        slashes = 0;
        if char == '{' && !escaped {
            depth += 1;
            if depth > MAX_DEPTH {
                return Err(ParseError {
                    message: format!("LaTeX nesting exceeds the {MAX_DEPTH}-level limit"),
                    position: index,
                });
            }
        } else if char == '}' && !escaped {
            depth = depth.saturating_sub(1);
        }
    }
    Ok(())
}

struct Parser {
    source: Vec<char>,
    boundaries: Vec<bool>,
    position: usize,
    depth: usize,
    mode: Mode,
}

type Stop<'a> = &'a dyn Fn(&Parser) -> bool;

impl Parser {
    fn row(&mut self, stop: Stop<'_>) -> Result<Vec<Node>> {
        let mut body = Vec::new();
        while !self.done() {
            self.skip_whitespace();
            if self.done() || stop(self) {
                break;
            }
            let current = self.peek();
            if current == Some('}') {
                break;
            }
            if current == Some('^') || current == Some('_') {
                self.position += 1;
                let script = Box::new(self.argument()?);
                let previous = body.pop().unwrap_or(Node::Row(Vec::new()));
                let mut scripts = match previous {
                    scripts @ Node::Scripts { .. } => scripts,
                    base => Node::Scripts { base: Box::new(base), superscript: None, subscript: None },
                };
                if let Node::Scripts { superscript, subscript, .. } = &mut scripts {
                    match current {
                        Some('^') => *superscript = Some(script),
                        _ => *subscript = Some(script),
                    }
                }
                body.push(scripts);
                continue;
            }
            if current == Some('\\') && self.limits_modifier(&mut body) {
                continue;
            }
            if let Some(atom) = self.atom(stop)? {
                body.push(atom);
            }
        }
        Ok(body)
    }

    /// The next atom, or `None` for a directive that makes none, such as `\displaystyle`.
    fn atom(&mut self, stop: Stop<'_>) -> Result<Option<Node>> {
        self.depth += 1;
        let result = if self.depth > MAX_DEPTH {
            self.fail(format!("LaTeX nesting exceeds the {MAX_DEPTH}-level limit"))
        } else {
            self.atom_inner(stop)
        };
        self.depth -= 1;
        result
    }

    fn atom_inner(&mut self, stop: Stop<'_>) -> Result<Option<Node>> {
        match self.peek() {
            Some('{') => self.group().map(Some),
            Some('\\') => {
                let mut atom = self.command(stop)?;
                if let Some(value) = atom.as_mut().and_then(unwrap_value) {
                    value.push_str(&self.read_marks());
                }
                Ok(atom)
            }
            Some('~') => {
                self.position += 1;
                Ok(Some(Node::Space(1)))
            }
            _ => {
                let value = self.read_literal();
                let role = infer_role(value.get(..value.chars().next().map_or(0, char::len_utf8)).unwrap_or(""));
                Ok(Some(Node::Symbol { value, role: Some(role) }))
            }
        }
    }

    fn command(&mut self, stop: Stop<'_>) -> Result<Option<Node>> {
        let start = self.position;
        let command = self.read_command()?;
        let command = command.as_str();
        Ok(Some(match command {
            "\\" => Node::Row(Vec::new()),
            "limits" | "nolimits" | "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle" => {
                return Ok(None);
            }
            _ => self.command_node(command, start, stop)?,
        }))
    }

    fn command_node(&mut self, command: &str, start: usize, stop: Stop<'_>) -> Result<Node> {
        match command {
            "begin" => return self.environment(),
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                self.skip_whitespace();
                let mut align = None;
                if command == "cfrac" && self.peek() == Some('[') {
                    // `[`, `l` or `r` or nothing, then `]`; an incomplete source may end before the `]`.
                    let side = self.source.get(self.position + 1).copied().filter(|c| *c == 'l' || *c == 'r');
                    let close = self.position + 1 + usize::from(side.is_some());
                    let closed = self.source.get(close) == Some(&']');
                    if !closed && !(self.mode.incomplete && close == self.source.len()) {
                        return self.fail("Unsupported \\cfrac alignment; expected [l], [r], or []".into());
                    }
                    self.position = close + usize::from(closed);
                    align = match side {
                        Some('l') => Some(Align::Left),
                        Some('r') => Some(Align::Right),
                        _ => None,
                    };
                }
                return Ok(Node::Fraction {
                    numerator: Box::new(self.argument()?),
                    denominator: Box::new(self.argument()?),
                    bar: true,
                    align,
                });
            }
            "binom" | "dbinom" | "tbinom" => {
                let fraction = Node::Fraction {
                    numerator: Box::new(self.argument()?),
                    denominator: Box::new(self.argument()?),
                    bar: false,
                    align: None,
                };
                return Ok(Node::Delimited { left: "(".into(), body: Box::new(fraction), right: ")".into() });
            }
            "sqrt" => {
                let index = self.optional_argument()?.map(Box::new);
                return Ok(Node::Root { body: Box::new(self.argument()?), index });
            }
            "left" => return self.left_right(),
            "middle" => {
                return Ok(Node::Symbol { value: self.read_delimiter()?, role: None });
            }
            "right" | "end" => {
                self.position = start;
                return self.fail(format!("Unexpected \\{command}"));
            }
            _ => {}
        }
        if let Some(accent) = accent(command) {
            return Ok(Node::Accent { accent, body: Box::new(self.argument()?) });
        }
        if let Some(variant) = variant(command) {
            let body = match command {
                "textrm" => Node::Text(self.read_text_group()?),
                _ => self.argument()?,
            };
            return Ok(Node::Variant { variant, body: Box::new(body) });
        }
        match command {
            "text" | "mbox" => return Ok(Node::Text(self.read_text_group()?)),
            "operatorname" => {
                let star = self.peek() == Some('*');
                if star {
                    self.position += 1;
                }
                let limits = if star { Limits::Always } else { Limits::Never };
                return Ok(Node::Operator { value: self.read_text_group()?, limits });
            }
            "overset" | "stackrel" => {
                let over = Box::new(self.argument()?);
                let base = Box::new(self.argument()?);
                return Ok(Node::OverUnder { base, over: Some(over), under: None });
            }
            "underset" => {
                let under = Box::new(self.argument()?);
                let base = Box::new(self.argument()?);
                return Ok(Node::OverUnder { base, over: None, under: Some(under) });
            }
            "overbrace" | "underbrace" => {
                return Ok(Node::Brace { body: Box::new(self.argument()?), over: command == "overbrace" });
            }
            "textcolor" => {
                let color = self.read_raw_group()?;
                return Ok(Node::Color { color, body: Box::new(self.argument()?) });
            }
            "color" => {
                let color = self.read_raw_group()?;
                return Ok(Node::Color { color, body: Box::new(row(self.row(stop)?)) });
            }
            "not" => {
                self.skip_whitespace();
                // A trailing negation applies to the empty symbol.
                if self.done() {
                    return Ok(Node::Symbol { value: negate(""), role: Some(infer_role("")) });
                }
                let mut target = self.argument()?;
                if let Node::Symbol { value, .. } = unwrap_style(&mut target) {
                    *value = negate(value);
                    return Ok(target);
                }
                return Ok(Node::Row(vec![Node::Symbol { value: "¬".into(), role: None }, target]));
            }
            "pmod" => {
                return Ok(Node::Row(vec![
                    Node::Space(1),
                    Node::Text("(mod ".into()),
                    self.argument()?,
                    Node::Text(")".into()),
                ]));
            }
            "mod" | "bmod" => {
                return Ok(Node::Operator { value: "mod".into(), limits: Limits::Never });
            }
            "displaylines" => {
                self.skip_whitespace();
                if self.mode.incomplete && self.done() {
                    let rows = vec![vec![placeholder()]];
                    return Ok(Node::Matrix { rows, environment: Environment::Gathered, columns: None });
                }
                self.expect_token("{")?;
                return self.matrix(Environment::Gathered, "}", None);
            }
            _ => {}
        }
        if matches!(command.strip_suffix(['l', 'r', 'm']).unwrap_or(command), "big" | "Big" | "bigg" | "Bigg") {
            return Ok(Node::Symbol { value: self.read_delimiter()?, role: None });
        }
        if let Some(width) = symbols::spacing(command) {
            return Ok(Node::Space(width));
        }
        if let Some((value, role)) = symbols::symbol(command) {
            return Ok(Node::Symbol { value: value.into(), role: Some(role) });
        }
        if let Some(value) = symbols::large_operator(command) {
            let limits = if command.contains("int") { Limits::Never } else { Limits::Display };
            return Ok(Node::Operator { value: value.into(), limits });
        }
        if symbols::is_named_operator(command) {
            let display = command.starts_with("lim") || command == "min" || command == "max";
            let limits = if display { Limits::Display } else { Limits::Never };
            return Ok(Node::Operator { value: command.into(), limits });
        }
        if command == "backslash" {
            return Ok(Node::Symbol { value: "\\".into(), role: None });
        }
        if let Some(value) = symbols::delimiter(&format!("\\{command}")).or_else(|| symbols::delimiter(command)) {
            return Ok(Node::Symbol { value: value.into(), role: None });
        }
        if matches!(command, "{" | "}" | "%" | "#" | "$" | "&" | "_") {
            return Ok(Node::Symbol { value: command.into(), role: None });
        }
        if self.mode.permissive {
            return Ok(Node::Text(format!("\\{command}")));
        }
        self.fail_at(format!("Unsupported command \\{command}"), start)
    }

    fn environment(&mut self) -> Result<Node> {
        let raw = self.read_raw_group()?;
        let name = raw.strip_suffix('*').unwrap_or(&raw);
        let Some(environment) = environment(name) else { return self.fail(format!("Unsupported environment {name}")) };
        let columns = match environment {
            Environment::Array => {
                let (columns, closed) = self.read_raw(false)?;
                let columns: String = columns.chars().filter(|c| !c.is_whitespace()).collect();
                // An incomplete source may end in the columns before their first alignment.
                let valid = columns.chars().all(|c| "lcr|".contains(c))
                    && (columns.chars().any(|c| "lcr".contains(c)) || !closed);
                if !valid {
                    return self.fail("Unsupported array columns; expected l, c, r, and |".into());
                }
                Some(columns)
            }
            _ => None,
        };
        self.matrix(environment, &format!("\\end{{{raw}}}"), columns)
    }

    fn matrix(&mut self, environment: Environment, end: &str, columns: Option<String>) -> Result<Node> {
        let mut rows = Vec::new();
        let mut cells = Vec::new();
        while !self.done() {
            self.skip_whitespace();
            if self.done() || (self.starts_with(end) && cells.is_empty()) {
                break;
            }
            let cell_start = self.position;
            let cell = self.row(&|parser| {
                parser.peek() == Some('&')
                    || parser.starts_with("\\\\")
                    || parser.starts_with(end)
                    || parser.is_command("end")
            })?;
            cells.push(row(cell));
            self.skip_whitespace();
            if self.peek() == Some('&') {
                self.position += 1;
                self.skip_whitespace();
                if self.mode.incomplete && self.done() {
                    cells.push(placeholder());
                }
                continue;
            }
            if self.starts_with("\\\\") {
                self.position += 2;
                self.skip_optional_bracket();
                rows.push(std::mem::take(&mut cells));
                continue;
            }
            if self.starts_with(end) {
                break;
            }
            // Empty cells are valid only when a cell, row, or closing delimiter advances the parser.
            if self.position == cell_start {
                let name = ENVIRONMENTS.iter().find(|(_, value)| *value == environment).map_or("", |(name, _)| name);
                return self.fail(format!("Unexpected \"{}\" in {name}", self.peek_str()));
            }
        }
        let closed = self.starts_with(end);
        if !closed && !(self.mode.incomplete && self.done()) {
            return self.fail(format!("Missing {end}"));
        }
        if closed {
            self.position += end.chars().count();
        } else if rows.is_empty() && cells.is_empty() {
            cells.push(placeholder());
        }
        if !cells.is_empty() || rows.is_empty() {
            rows.push(cells);
        }
        Ok(Node::Matrix { rows, environment, columns })
    }

    fn left_right(&mut self) -> Result<Node> {
        let left = self.read_delimiter()?;
        let at_right = |parser: &Parser| parser.is_command("right");
        let nodes = self.row(&at_right)?;
        if !at_right(self) {
            if self.mode.incomplete && self.done() {
                let body = if nodes.is_empty() { placeholder() } else { row(nodes) };
                return Ok(Node::Delimited { left, body: Box::new(body), right: String::new() });
            }
            return self.fail("Missing \\right".into());
        }
        let body = row(nodes);
        self.read_command()?;
        let right = self.read_delimiter()?;
        Ok(Node::Delimited { left, body: Box::new(body), right })
    }

    fn argument(&mut self) -> Result<Node> {
        loop {
            self.skip_whitespace();
            if self.peek() == Some('{') {
                return self.group();
            }
            if self.done() {
                if self.mode.incomplete {
                    return Ok(placeholder());
                }
                return self.fail("Expected an argument".into());
            }
            if self.peek() == Some('}') {
                return self.fail("Unexpected closing group".into());
            }
            if let Some(atom) = self.atom(&|_| false)? {
                return Ok(atom);
            }
        }
    }

    fn group(&mut self) -> Result<Node> {
        self.expect_token("{")?;
        let body = self.row(&|_| false)?;
        self.close("}", body)
    }

    fn optional_argument(&mut self) -> Result<Option<Node>> {
        self.skip_whitespace();
        if self.peek() != Some('[') {
            return Ok(None);
        }
        self.position += 1;
        let body = self.row(&|parser| parser.peek() == Some(']'))?;
        self.close("]", body).map(Some)
    }

    /// `body` once `close` ends it; an incomplete source may end first, an empty body then being a placeholder.
    fn close(&mut self, close: &str, body: Vec<Node>) -> Result<Node> {
        if self.mode.incomplete && self.done() {
            return Ok(if body.is_empty() { placeholder() } else { row(body) });
        }
        self.expect_token(close)?;
        Ok(row(body))
    }

    fn skip_optional_bracket(&mut self) {
        self.skip_whitespace();
        if self.peek() != Some('[') {
            return;
        }
        let mut depth = 0usize;
        while let Some(char) = self.next() {
            if char == '[' {
                depth += 1;
            }
            if char == ']' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return;
                }
            }
        }
    }

    fn read_delimiter(&mut self) -> Result<String> {
        self.skip_whitespace();
        if self.done() {
            if self.mode.incomplete {
                return Ok(String::new());
            }
            return self.fail("Expected a delimiter".into());
        }
        if self.peek() == Some('}') {
            return self.fail("Unexpected closing group".into());
        }
        let start = self.position;
        if self.peek() == Some('\\') {
            let command = self.read_command()?;
            if let Some(delimiter) =
                symbols::delimiter(&format!("\\{command}")).or_else(|| symbols::delimiter(&command))
            {
                return Ok(self.with_marks(delimiter.to_owned()));
            }
            // A lone `\` that ends an incomplete source may still become one.
            if self.mode.incomplete && self.done() && self.position == start + 1 {
                return Ok(String::new());
            }
            if !self.mode.permissive {
                return self.fail_at(format!("Unsupported delimiter \\{command}"), start);
            }
            return Ok(self.with_marks(command));
        }
        let token = self.peek_str();
        if let Some(delimiter) = symbols::delimiter(&token) {
            self.position += 1;
            return Ok(self.with_marks(delimiter.to_owned()));
        }
        if !self.mode.permissive {
            return self.fail(format!("Unsupported delimiter {token}"));
        }
        Ok(self.read_literal())
    }

    /// `delimiter` with the marks after it; an invisible one (`.`) takes them away too.
    fn with_marks(&mut self, delimiter: String) -> String {
        let marks = self.read_marks();
        if delimiter.is_empty() {
            return delimiter;
        }
        delimiter + &marks
    }

    /// The rest of the grapheme at the position, cut before TeX syntax so a prepended character does not take it.
    fn read_literal(&mut self) -> String {
        let start = self.position;
        let mut end = start + 1;
        while !self.boundaries[end] && !is_syntax(self.source[end]) {
            end += 1;
        }
        self.position = end;
        self.source[start..end].iter().collect()
    }

    /// The combining marks that continue the grapheme at the position, which stay on the atom before them. Like a
    /// literal, they stop before TeX syntax that a prepended character joins to its grapheme.
    fn read_marks(&mut self) -> String {
        let start = self.position;
        while self.position < self.source.len()
            && !self.boundaries[self.position]
            && !is_syntax(self.source[self.position])
        {
            self.position += 1;
        }
        self.source[start..self.position].iter().collect()
    }

    fn read_command(&mut self) -> Result<String> {
        self.expect_token("\\")?;
        let Some(next) = self.peek() else { return Ok("\\".into()) };
        if !is_command_letter(next) {
            self.position += 1;
            return Ok(next.into());
        }
        let start = self.position;
        while self.peek().is_some_and(is_command_letter) {
            self.position += 1;
        }
        let command = self.source[start..self.position].iter().collect();
        if self.peek() == Some(' ') {
            self.position += 1;
        }
        Ok(command)
    }

    /// The source of a `{…}` group without its comments.
    fn read_raw_group(&mut self) -> Result<String> {
        self.read_raw(false).map(|(value, _)| value)
    }

    /// The source of a `{…}` group, without its comments unless `comments`, and whether it closed: an incomplete
    /// source may end inside it.
    fn read_raw(&mut self, comments: bool) -> Result<(String, bool)> {
        self.skip_whitespace();
        if self.mode.incomplete && self.done() {
            return Ok((String::new(), false));
        }
        self.expect_token("{")?;
        let start = self.position;
        let mut value = String::new();
        let mut depth = 1usize;
        while let Some(char) = self.next() {
            let escaped = matches!(char, '{' | '}' | '%') && self.is_escaped(self.position - 1);
            if char == '%' && !escaped && !comments {
                while self.peek().is_some_and(|c| c != '\n' && c != '\r') {
                    self.position += 1;
                }
                if self.peek() == Some('\r') {
                    self.position += 1;
                }
                if self.peek() == Some('\n') {
                    self.position += 1;
                }
                continue;
            }
            if char == '{' && !escaped {
                depth += 1;
            }
            if char == '}' && !escaped {
                depth -= 1;
                if depth == 0 {
                    return Ok((value, true));
                }
            }
            value.push(char);
        }
        if self.mode.incomplete {
            return Ok((value, false));
        }
        self.fail_at("Unterminated group".into(), start)
    }

    fn limits_modifier(&mut self, body: &mut [Node]) -> bool {
        let Some(name) = ["limits", "nolimits"].into_iter().find(|name| {
            self.starts_with(&format!("\\{name}"))
                && !self.source.get(self.position + 1 + name.len()).is_some_and(|&c| is_command_letter(c))
        }) else {
            return false;
        };
        self.position += 1 + name.len();
        if let Some(Node::Operator { limits, .. }) = body.last_mut().map(limits_target) {
            *limits = if name == "limits" { Limits::Always } else { Limits::Never };
        }
        true
    }

    /// Whether `\name` starts here, not a longer command.
    fn is_command(&self, name: &str) -> bool {
        self.starts_with(&format!("\\{name}"))
            && !self.source.get(self.position + 1 + name.len()).is_some_and(|&c| is_command_letter(c))
    }

    fn is_escaped(&self, index: usize) -> bool {
        self.source[..index].iter().rev().take_while(|&&c| c == '\\').count() % 2 == 1
    }

    fn read_text_group(&mut self) -> Result<String> {
        let (raw, closed) = self.read_raw(true)?;
        let raw: Vec<char> =
            if raw.is_empty() && !closed { PLACEHOLDER.chars().collect() } else { raw.chars().collect() };
        let mut text = String::new();
        let mut index = 0;
        while index < raw.len() {
            let char = raw[index];
            // The escaped-character pattern excludes line breaks.
            if char != '\\' || raw.get(index + 1).is_none_or(|&c| c == '\n' || c == '\r') {
                text.push(if char == '~' { ' ' } else { char });
                index += 1;
                continue;
            }
            let start = index + 1;
            let mut end = start;
            while raw.get(end).is_some_and(|&c| is_command_letter(c)) {
                end += 1;
            }
            let end = if end == start { start + 1 } else { end };
            let command: String = raw[start..end].iter().collect();
            if command.chars().count() == 1 && "{}%#$&_ ".contains(command.as_str()) {
                text.push_str(&command);
            } else if command == "textbackslash" {
                text.push('\\');
            } else if command == "!" {
            } else if let Some(width) = symbols::spacing(&command) {
                text.push_str(&" ".repeat(width.max(1)));
            } else {
                text.push('\\');
                text.extend(command.chars().map(|c| if c == '~' { ' ' } else { c }));
            }
            index = end;
        }
        Ok(text)
    }

    fn skip_whitespace(&mut self) {
        while let Some(char) = self.peek() {
            if char.is_whitespace() {
                self.position += 1;
            } else if char == '%' {
                while self.peek().is_some_and(|c| c != '\n' && c != '\r') {
                    self.position += 1;
                }
            } else {
                break;
            }
        }
    }

    fn expect_token(&mut self, value: &str) -> Result<()> {
        if !self.starts_with(value) {
            return self.fail(format!("Expected \"{value}\""));
        }
        self.position += value.chars().count();
        Ok(())
    }

    fn starts_with(&self, value: &str) -> bool {
        let mut index = self.position;
        value.chars().all(|char| {
            let matched = self.source.get(index) == Some(&char);
            index += 1;
            matched
        })
    }

    fn peek(&self) -> Option<char> {
        self.source.get(self.position).copied()
    }

    fn peek_str(&self) -> String {
        self.peek().map(String::from).unwrap_or_default()
    }

    fn next(&mut self) -> Option<char> {
        let char = self.peek();
        if char.is_some() {
            self.position += 1;
        }
        char
    }

    fn done(&self) -> bool {
        self.position >= self.source.len()
    }

    fn fail<T>(&self, message: String) -> Result<T> {
        self.fail_at(message, self.position)
    }

    fn fail_at<T>(&self, message: String, position: usize) -> Result<T> {
        Err(ParseError { message, position })
    }
}

fn placeholder() -> Node {
    Node::Symbol { value: PLACEHOLDER.into(), role: None }
}

fn row(mut body: Vec<Node>) -> Node {
    if body.len() == 1 {
        return body.remove(0);
    }
    Node::Row(body)
}

/// The characters a literal stops at.
fn is_syntax(char: char) -> bool {
    "\\{}[]^_~&%".contains(char) || char.is_whitespace()
}

/// The value of an atom under its styles, to which marks after it belong.
fn unwrap_value(node: &mut Node) -> Option<&mut String> {
    match unwrap_style(node) {
        Node::Symbol { value, .. } | Node::Text(value) | Node::Operator { value, .. } => Some(value),
        _ => None,
    }
}

/// `node` under its variants and colors.
fn unwrap_style(node: &mut Node) -> &mut Node {
    match node {
        Node::Variant { body, .. } | Node::Color { body, .. } => unwrap_style(body),
        node => node,
    }
}

/// What `\limits` after `node` changes: the operator under its styles and scripts.
fn limits_target(node: &mut Node) -> &mut Node {
    match node {
        Node::Variant { body, .. } | Node::Color { body, .. } | Node::Scripts { base: body, .. } => limits_target(body),
        node => node,
    }
}

fn is_command_letter(char: char) -> bool {
    char.is_ascii_alphabetic() || char == '@'
}

/// An empty literal at end of input has binary spacing.
fn infer_role(value: &str) -> Role {
    if "+-*/×÷±∓".contains(value) {
        return Role::Binary;
    }
    if "=<>≤≥≠≈∈∉⊂⊃".contains(value) {
        return Role::Relation;
    }
    if ",;:".contains(value) {
        return Role::Punctuation;
    }
    if "([{".contains(value) {
        return Role::Opening;
    }
    if ")]}".contains(value) {
        return Role::Closing;
    }
    Role::Ordinary
}

fn negate(value: &str) -> String {
    let negated = match value {
        "=" => "≠",
        "∈" => "∉",
        "∋" => "∌",
        "≡" => "≢",
        "≈" => "≉",
        "∼" => "≁",
        "<" => "≮",
        ">" => "≯",
        "≤" => "≰",
        "≥" => "≱",
        "⊂" => "⊄",
        "⊃" => "⊅",
        "⊆" => "⊈",
        "⊇" => "⊉",
        "∣" => "∤",
        "∥" => "∦",
        _ => return format!("{value}\u{338}"),
    };
    negated.into()
}

fn accent(command: &str) -> Option<Accent> {
    Some(match command {
        "hat" => Accent::Hat,
        "widehat" => Accent::Widehat,
        "bar" => Accent::Bar,
        "overline" => Accent::Overline,
        "underline" => Accent::Underline,
        "vec" => Accent::Vec,
        "tilde" | "widetilde" => Accent::Tilde,
        "dot" => Accent::Dot,
        "ddot" => Accent::Ddot,
        _ => return None,
    })
}

fn variant(command: &str) -> Option<Variant> {
    Some(match command {
        "mathrm" | "textrm" | "mathnormal" => Variant::Normal,
        "mathbf" | "boldsymbol" | "bm" => Variant::Bold,
        "mathit" => Variant::Italic,
        "mathsf" => Variant::Sans,
        "mathtt" => Variant::Monospace,
        "mathbb" => Variant::DoubleStruck,
        "mathcal" | "mathscr" => Variant::Script,
        "mathfrak" => Variant::Fraktur,
        _ => return None,
    })
}

const ENVIRONMENTS: &[(&str, Environment)] = &[
    ("matrix", Environment::Matrix),
    ("pmatrix", Environment::Pmatrix),
    ("bmatrix", Environment::Bmatrix),
    ("Bmatrix", Environment::BigBmatrix),
    ("vmatrix", Environment::Vmatrix),
    ("Vmatrix", Environment::BigVmatrix),
    ("cases", Environment::Cases),
    ("aligned", Environment::Aligned),
    ("align", Environment::Align),
    ("gathered", Environment::Gathered),
    ("gather", Environment::Gather),
    ("smallmatrix", Environment::Smallmatrix),
    ("array", Environment::Array),
];

fn environment(name: &str) -> Option<Environment> {
    ENVIRONMENTS.iter().find(|(key, _)| *key == name).map(|(_, environment)| *environment)
}

}

pub mod layout {
//! Terminal-cell layout for parsed TeX formulas.


use super::parse::{Accent, Align, Environment, Limits, Node, Role, Variant};

/// How a cell is styled. The color is the name or value `\textcolor` gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub color: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub dim: bool,
}

/// One grapheme of a formula and its style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub style: Style,
}

/// Rows of cells. Empty cells also occupy the trailing columns of a wide grapheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: usize,
    pub height: usize,
    /// The row neighbors align on: a fraction's rule or the middle of a matrix.
    pub baseline: usize,
    pub cells: Vec<Vec<Option<Cell>>>,
}

impl std::fmt::Display for Layout {
    /// Rows as text, without trailing blanks.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let rows: Vec<String> = self
            .cells
            .iter()
            .map(|row| {
                let mut output = String::new();
                let mut x = 0;
                while x < self.width {
                    match &row[x] {
                        Some(cell) => {
                            output.push_str(&cell.text);
                            x += cell_width(&cell.text).max(1) as usize;
                        }
                        None => {
                            output.push(' ');
                            x += 1;
                        }
                    }
                }
                output.trim_end().to_owned()
            })
            .collect();
        f.write_str(&rows.join("\n"))
    }
}

/// Options for display and inline layout.
#[derive(Clone, Debug)]
pub struct Options {
    /// Operator limits above and below, as display math sets them.
    pub display: bool,
    /// Unicode super- and subscript characters where every script character has one.
    pub compact_scripts: bool,
    pub color: Option<String>,
    /// Allow the extended inline script alphabet.
    pub inline: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { display: true, compact_scripts: true, color: None, inline: false }
    }
}

/// Total cell budget across intermediate blocks. Even a short ragged matrix can occupy a large rectangle.
pub const MAX_CELLS: usize = 1 << 20;

/// Maximum cells in a single block.
pub const BLOCK_CELLS: usize = 16384;

thread_local! {
    /// The cells the running [`layout`] may still allocate; `None` once it ran out.
    static BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Lays `node` out, or `None` when it needs more than [`MAX_CELLS`].
pub fn layout(node: &Node, options: &Options) -> Option<Layout> {
    let context = Context {
        display: options.display,
        compact: options.compact_scripts,
        inline: options.inline,
        style: Style { color: options.color.clone(), ..Style::default() },
        variant: None,
    };
    BUDGET.set(Some(MAX_CELLS));
    let block = layout_node(node, &context);
    BUDGET.take()?;
    Some(Layout {
        width: block.width as usize,
        height: block.height as usize,
        baseline: block.baseline as usize,
        cells: block.cells,
    })
}

#[derive(Clone)]
struct Context {
    display: bool,
    compact: bool,
    inline: bool,
    style: Style,
    variant: Option<Variant>,
}

struct Block {
    width: i32,
    height: i32,
    baseline: i32,
    cells: Vec<Vec<Option<Cell>>>,
}

fn layout_node(node: &Node, context: &Context) -> Block {
    match node {
        Node::Row(body) => layout_row(body, context),
        Node::Symbol { value, .. } | Node::Text(value) | Node::Operator { value, .. } => {
            text_box(&apply_variant(value, context.variant), &context.style)
        }
        Node::Space(width) => blank(*width as i32, 1, 0),
        Node::Fraction { numerator, denominator, bar, align } => {
            layout_fraction(numerator, denominator, *bar, *align, context)
        }
        Node::Root { body, index } => layout_root(body, index.as_deref(), context),
        Node::Scripts { base, superscript, subscript } => {
            layout_scripts(base, superscript.as_deref(), subscript.as_deref(), context)
        }
        Node::Delimited { left, body, right } => layout_delimited(left, body, right, context),
        Node::Matrix { rows, environment, columns } => layout_matrix(rows, *environment, columns.as_deref(), context),
        Node::Brace { body, over } => layout_brace(body, *over, context),
        Node::Accent { accent, body } => layout_accent(*accent, body, context),
        Node::Variant { variant, body } => layout_node(body, &with_variant(context, *variant)),
        Node::OverUnder { base, over, under } => over_under(
            layout_node(base, context),
            over.as_deref().map(|node| layout_node(node, context)),
            under.as_deref().map(|node| layout_node(node, context)),
        ),
        Node::Color { color, body } => {
            let mut context = context.clone();
            context.style.color = Some(color.clone());
            layout_node(body, &context)
        }
    }
}

fn layout_row(nodes: &[Node], context: &Context) -> Block {
    if nodes.is_empty() {
        return blank(0, 1, 0);
    }
    let mut blocks = Vec::new();
    let mut previous: Option<Role> = None;
    for (index, node) in nodes.iter().enumerate() {
        let role = normalize_binary(node_role(node), previous, next_significant_role(&nodes[index + 1..]));
        if needs_space(previous, role, blocks.len()) {
            blocks.push(blank(1, 1, 0));
        }
        blocks.push(layout_node(node, context));
        if !matches!(node, Node::Space(_)) {
            previous = Some(role.unwrap_or(Role::Ordinary));
        }
    }
    hpack(blocks)
}

fn layout_fraction(numerator: &Node, denominator: &Node, bar: bool, align: Option<Align>, context: &Context) -> Block {
    let numerator = layout_node(numerator, context);
    let denominator = layout_node(denominator, context);
    let width = numerator.width.max(denominator.width) + 2;
    // Barless fractions (binomials) still reserve an axis row so surrounding atoms and their stretching
    // parentheses align between the two entries.
    let gap = 1;
    let height = numerator.height + denominator.height + gap;
    let baseline = numerator.height;
    let mut result = blank(width, height, baseline);
    let numerator_x = match align {
        Some(Align::Left) => 1,
        Some(Align::Right) => width - numerator.width - 1,
        None => (width - numerator.width) / 2,
    };
    overlay(&mut result, &numerator, numerator_x, 0);
    if bar {
        draw_horizontal(&mut result, numerator.height, 0, width, "─", &context.style);
    }
    overlay(&mut result, &denominator, (width - denominator.width) / 2, numerator.height + gap);
    result
}

/// The radical `√` on the radicand's baseline, under an overbar that starts with `╭`; the index sits above the `√`,
/// its full height above the overbar.
fn layout_root(body: &Node, index: Option<&Node>, context: &Context) -> Block {
    let body = layout_node(body, context);
    let index = index.map(|index| layout_node(index, context));
    let index_width = index.as_ref().map_or(0, |index| (index.width - 1).max(0));
    let body_x = index_width + 2;
    let top = index.as_ref().map_or(1, |index| index.height);
    let mut result = blank(body_x + body.width, top + body.height, top + body.baseline);
    let style = &context.style;
    set_cell(&mut result, body_x - 1, top - 1, "╭", style);
    draw_horizontal(&mut result, top - 1, body_x, body.width, "─", style);
    let baseline = result.baseline;
    set_cell(&mut result, body_x - 2, baseline, "√", style);
    overlay(&mut result, &body, body_x, top);
    if let Some(index) = &index {
        overlay(&mut result, index, 0, 0);
    }
    result
}

fn layout_scripts(base: &Node, superscript: Option<&Node>, subscript: Option<&Node>, context: &Context) -> Block {
    let limits = match script_target(base) {
        Node::Brace { .. } | Node::Operator { limits: Limits::Always, .. } => true,
        Node::Operator { limits: Limits::Display, .. } => context.display,
        _ => false,
    };
    let base = layout_node(base, context);
    // An empty script adds no geometry. Each script is laid out once: nested scripts would otherwise double the work
    // at every level.
    let superscript = superscript.map(|node| (node, layout_node(node, context))).filter(|s| s.1.width > 0);
    let subscript = subscript.map(|node| (node, layout_node(node, context))).filter(|s| s.1.width > 0);
    if limits {
        return over_under(base, superscript.map(|s| s.1), subscript.map(|s| s.1));
    }

    if context.compact && base.height == 1 {
        let compact = |script: &Option<(&Node, Block)>, superscript: bool| match script {
            Some((node, _)) => script_text(node, superscript, context.inline),
            None => Some(String::new()),
        };
        if let (Some(superscript), Some(subscript)) = (compact(&superscript, true), compact(&subscript, false)) {
            let scripts = text_box(&(superscript + &subscript), &context.style);
            return hpack(vec![base, scripts]);
        }
    }

    let superscript = superscript.map(|s| s.1);
    let subscript = subscript.map(|s| s.1);
    let script_width = superscript.as_ref().map_or(0, |s| s.width).max(subscript.as_ref().map_or(0, |s| s.width));
    let top = superscript.as_ref().map_or(0, |s| s.height);
    let bottom = subscript.as_ref().map_or(0, |s| s.height);
    let mut result = blank(base.width + script_width, top + base.height + bottom, top + base.baseline);
    overlay(&mut result, &base, 0, top);
    if let Some(superscript) = &superscript {
        overlay(&mut result, superscript, base.width, 0);
    }
    if let Some(subscript) = &subscript {
        overlay(&mut result, subscript, base.width, top + base.height);
    }
    result
}

fn over_under(base: Block, over: Option<Block>, under: Option<Block>) -> Block {
    let width = base.width.max(over.as_ref().map_or(0, |b| b.width)).max(under.as_ref().map_or(0, |b| b.width));
    let over_height = over.as_ref().map_or(0, |b| b.height);
    let height = over_height + base.height + under.as_ref().map_or(0, |b| b.height);
    let mut result = blank(width, height, over_height + base.baseline);
    if let Some(over) = &over {
        overlay(&mut result, over, (width - over.width) / 2, 0);
    }
    overlay(&mut result, &base, (width - base.width) / 2, over_height);
    if let Some(under) = &under {
        overlay(&mut result, under, (width - under.width) / 2, over_height + base.height);
    }
    result
}

/// The node whose kind places scripts: the base under its styles and inner scripts.
fn script_target(node: &Node) -> &Node {
    match node {
        Node::Variant { body, .. } | Node::Color { body, .. } | Node::Scripts { base: body, .. } => script_target(body),
        node => node,
    }
}

/// Returns compact script text only if the alphabet covers every character.
pub(crate) fn script_text(node: &Node, superscript: bool, inline: bool) -> Option<String> {
    let (base, extra) = if superscript { (SUPERSCRIPTS, INLINE_SUPERSCRIPTS) } else { (SUBSCRIPTS, INLINE_SUBSCRIPTS) };
    simple_text(node)?
        .chars()
        .map(|c| base.iter().chain(if inline { extra } else { &[] }).find(|(from, _)| *from == c).map(|(_, to)| *to))
        .collect()
}

fn layout_delimited(left: &str, body: &Node, right: &str, context: &Context) -> Block {
    let body = layout_node(body, context);
    let left = delimiter_box(left, body.height, body.baseline, true, &context.style);
    let right = delimiter_box(right, body.height, body.baseline, false, &context.style);
    hpack(vec![left, body, right])
}

fn layout_matrix(rows: &[Vec<Node>], environment: Environment, columns: Option<&str>, context: &Context) -> Block {
    let cell_rows: Vec<Vec<Block>> =
        rows.iter().map(|row| row.iter().map(|cell| layout_node(cell, context)).collect()).collect();
    let alignments: Option<Vec<char>> = columns.map(|columns| columns.chars().filter(|c| "lcr".contains(*c)).collect());
    let rules: Vec<i32> = columns.map_or_else(Vec::new, |columns| {
        columns.split(['l', 'c', 'r']).map(|rule| rule.chars().count() as i32).collect()
    });
    let column_count = cell_rows.iter().map(Vec::len).chain(alignments.as_ref().map(Vec::len)).max().unwrap_or(0);
    let column_widths: Vec<i32> = (0..column_count)
        .map(|column| cell_rows.iter().filter_map(|row| row.get(column)).map(|cell| cell.width).max().unwrap_or(0))
        .collect();
    let ascents: Vec<i32> =
        cell_rows.iter().map(|row| row.iter().map(|cell| cell.baseline).max().unwrap_or(0).max(0)).collect();
    let descents: Vec<i32> = cell_rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.height - cell.baseline - 1).max().unwrap_or(0).max(0))
        .collect();
    let row_heights: Vec<i32> = ascents.iter().zip(&descents).map(|(ascent, descent)| ascent + 1 + descent).collect();
    let aligned = matches!(environment, Environment::Aligned | Environment::Align);
    let column_gap = if environment == Environment::Cases || aligned { 2 } else { 1 };
    let gaps: Vec<i32> = (0..=column_count)
        .map(|boundary| {
            let edge = boundary == 0 || boundary == column_count;
            match rules.get(boundary).copied().filter(|&rule| rule > 0) {
                Some(rule) => rule + if edge { 1 } else { 2 },
                None if edge => 0,
                None => column_gap,
            }
        })
        .collect();
    let width = column_widths.iter().sum::<i32>() + gaps.iter().sum::<i32>();
    let height = row_heights.iter().sum::<i32>().max(1);
    let mut result = blank(width, height, height / 2);

    let mut y = 0;
    for (row_index, cells) in cell_rows.iter().enumerate() {
        let mut x = gaps[0];
        for column in 0..column_count {
            let column_width = column_widths[column];
            if let Some(cell) = cells.get(column) {
                let alignment =
                    alignments.as_ref().and_then(|a| a.get(column).copied()).unwrap_or(match (environment, aligned) {
                        (Environment::Cases, _) => 'l',
                        (_, true) if column % 2 == 0 => 'r',
                        (_, true) => 'l',
                        _ => 'c',
                    });
                let cell_x = x + match alignment {
                    'l' => 0,
                    'r' => column_width - cell.width,
                    _ => (column_width - cell.width) / 2,
                };
                overlay(&mut result, cell, cell_x, y + ascents[row_index] - cell.baseline);
            }
            x += column_width + gaps[column + 1];
        }
        y += row_heights[row_index];
    }

    let mut boundary_x = 0;
    for (boundary, gap) in gaps.iter().enumerate() {
        for rule in 0..rules.get(boundary).copied().unwrap_or(0) {
            for row in 0..height {
                let x = boundary_x + i32::from(boundary != 0) + rule;
                set_cell(&mut result, x, row, "│", &context.style);
            }
        }
        boundary_x += gap + column_widths.get(boundary).copied().unwrap_or(0);
    }

    let Some((left, right)) = matrix_delimiters(environment) else { return result };
    let baseline = result.baseline;
    hpack(vec![
        delimiter_box(left, height, baseline, true, &context.style),
        result,
        delimiter_box(right, height, baseline, false, &context.style),
    ])
}

fn layout_brace(body: &Node, over: bool, context: &Context) -> Block {
    let body = layout_node(body, context);
    let width = body.width.max(3);
    let mut result = blank(width, body.height + 1, body.baseline + i32::from(over));
    let y = if over { 0 } else { body.height };
    overlay(&mut result, &body, (width - body.width) / 2, i32::from(over));
    let style = &context.style;
    draw_horizontal(&mut result, y, 0, width, "─", style);
    set_cell(&mut result, 0, y, if over { "╭" } else { "╰" }, style);
    set_cell(&mut result, width - 1, y, if over { "╮" } else { "╯" }, style);
    set_cell(&mut result, (width - 1) / 2, y, if over { "┴" } else { "┬" }, style);
    result
}

fn layout_accent(accent: Accent, body: &Node, context: &Context) -> Block {
    let body = layout_node(body, context);
    let style = &context.style;
    if accent == Accent::Underline {
        let mut result = blank(body.width, body.height + 1, body.baseline);
        overlay(&mut result, &body, 0, 0);
        draw_horizontal(&mut result, body.height, 0, body.width, "─", style);
        return result;
    }

    let mut result = blank(body.width, body.height + 1, body.baseline + 1);
    overlay(&mut result, &body, 0, 1);
    let mark = match accent {
        Accent::Hat | Accent::Widehat if body.width == 1 => "^",
        Accent::Hat | Accent::Widehat => "⌢",
        Accent::Bar | Accent::Overline => "─",
        Accent::Vec => "→",
        Accent::Tilde => "~",
        Accent::Dot => "·",
        Accent::Ddot | Accent::Underline => "¨",
    };
    if matches!(accent, Accent::Bar | Accent::Overline) {
        draw_horizontal(&mut result, 0, 0, body.width, mark, style);
    } else {
        set_cell(&mut result, ((body.width - cell_width(mark)) / 2).max(0), 0, mark, style);
    }
    result
}

fn delimiter_box(delimiter: &str, height: i32, baseline: i32, left: bool, style: &Style) -> Block {
    if delimiter.is_empty() {
        return blank(0, height, baseline);
    }
    if height <= 1 {
        return text_box(delimiter, style);
    }
    // Combining marks on a stretched delimiter stay on its middle row.
    let split = delimiter.chars().next().map_or(0, char::len_utf8);
    let (base, marks) = delimiter.split_at(split);
    let glyphs = delimiter_glyphs(base);
    // As wide as the widest glyph with the marks, which may make it wide (a keycap).
    let width = glyphs.iter().map(|glyph| cell_width(&format!("{glyph}{marks}"))).max().unwrap_or(0);
    let mut result = blank(width, height, baseline);
    for y in 0..height {
        let glyph = match y {
            0 => glyphs[0],
            y if y == height - 1 => glyphs[2],
            _ => glyphs[1],
        };
        set_cell(&mut result, 0, y, glyph, style);
    }
    if (base == "{" || base == "}") && height >= 3 {
        set_cell(&mut result, 0, height / 2, if left { "⎨" } else { "⎬" }, style);
    }
    if !marks.is_empty() {
        let glyph = result.cells[baseline.clamp(0, height - 1) as usize][0].as_ref().map_or("", |cell| &cell.text);
        let marked = format!("{glyph}{marks}");
        set_cell(&mut result, 0, baseline, &marked, style);
    }
    result
}

fn delimiter_glyphs(delimiter: &str) -> [&str; 3] {
    match delimiter {
        "(" => ["⎛", "⎜", "⎝"],
        ")" => ["⎞", "⎟", "⎠"],
        "[" => ["⎡", "⎢", "⎣"],
        "]" => ["⎤", "⎥", "⎦"],
        "{" => ["⎧", "⎪", "⎩"],
        "}" => ["⎫", "⎪", "⎭"],
        "⌊" => ["│", "│", "⌊"],
        "⌋" => ["│", "│", "⌋"],
        "⌈" => ["⌈", "│", "│"],
        "⌉" => ["⌉", "│", "│"],
        "⟨" => ["/", "│", "\\"],
        "⟩" => ["\\", "│", "/"],
        _ => [delimiter, delimiter, delimiter],
    }
}

fn matrix_delimiters(environment: Environment) -> Option<(&'static str, &'static str)> {
    Some(match environment {
        Environment::Pmatrix => ("(", ")"),
        Environment::Bmatrix => ("[", "]"),
        Environment::BigBmatrix => ("{", "}"),
        Environment::Vmatrix => ("│", "│"),
        Environment::BigVmatrix => ("║", "║"),
        Environment::Cases => ("{", ""),
        _ => return None,
    })
}

fn hpack(blocks: Vec<Block>) -> Block {
    if blocks.is_empty() {
        return blank(0, 1, 0);
    }
    let ascent = blocks.iter().map(|block| block.baseline).max().unwrap_or(0);
    let descent = blocks.iter().map(|block| block.height - block.baseline - 1).max().unwrap_or(0);
    let width = blocks.iter().map(|block| block.width).sum();
    let mut result = blank(width, ascent + descent + 1, ascent);
    let mut x = 0;
    for block in &blocks {
        overlay(&mut result, block, x, ascent - block.baseline);
        x += block.width;
    }
    result
}

fn text_box(text: &str, style: &Style) -> Block {
    let graphemes: Vec<&str> = super::grapheme::graphemes(text).collect();
    let width = graphemes.iter().map(|grapheme| cell_width(grapheme)).sum();
    let mut result = blank(width, 1, 0);
    let mut x = 0;
    for grapheme in graphemes {
        set_cell(&mut result, x, 0, grapheme, style);
        x += cell_width(grapheme);
    }
    result
}

fn blank(width: i32, height: i32, baseline: i32) -> Block {
    let (width, height) = (width.max(0), height.max(1));
    let cells = width as usize * height as usize;
    let left = BUDGET.get().filter(|_| cells <= BLOCK_CELLS).and_then(|left| left.checked_sub(cells));
    BUDGET.set(left);
    // Out of budget, the rest of the layout is thrown away: allocate nothing more.
    if left.is_none() {
        return Block { width: 0, height: 1, baseline: 0, cells: vec![Vec::new()] };
    }
    Block { width, height, baseline: baseline.max(0), cells: vec![vec![None; width as usize]; height as usize] }
}

fn overlay(target: &mut Block, source: &Block, x: i32, y: i32) {
    for (source_y, row) in source.cells.iter().enumerate() {
        for (source_x, cell) in row.iter().enumerate() {
            let Some(cell) = cell else { continue };
            let (cx, cy) = (x + source_x as i32, y + source_y as i32);
            if cx >= 0 && cy >= 0 && cx < target.width && cy < target.height {
                target.cells[cy as usize][cx as usize] = Some(cell.clone());
            }
        }
    }
}

fn draw_horizontal(block: &mut Block, y: i32, x: i32, width: i32, text: &str, style: &Style) {
    for offset in 0..width {
        set_cell(block, x + offset, y, text, style);
    }
}

fn set_cell(block: &mut Block, x: i32, y: i32, text: &str, style: &Style) {
    if x < 0 || y < 0 || x >= block.width || y >= block.height {
        return;
    }
    block.cells[y as usize][x as usize] = Some(Cell { text: text.to_owned(), style: style.clone() });
}

fn node_role(node: &Node) -> Option<Role> {
    match node {
        Node::Symbol { role, .. } => *role,
        // Use operator spacing around tall constructs without padding inside them.
        Node::Operator { .. } | Node::Fraction { .. } | Node::Root { .. } | Node::Matrix { .. } => Some(Role::Operator),
        Node::Scripts { base, .. } => node_role(base),
        Node::Variant { body, .. } | Node::Color { body, .. } => node_role(body),
        _ => None,
    }
}

fn needs_space(previous: Option<Role>, current: Option<Role>, count: usize) -> bool {
    use Role::*;
    if count == 0 || matches!(previous, Some(Punctuation | Opening)) || matches!(current, Some(Punctuation | Closing)) {
        return false;
    }
    matches!(previous, Some(Binary | Relation | Operator)) || matches!(current, Some(Binary | Relation | Operator))
}

fn normalize_binary(role: Option<Role>, previous: Option<Role>, next: Option<Role>) -> Option<Role> {
    use Role::*;
    if role != Some(Binary) {
        return role;
    }
    let unary = matches!(previous, None | Some(Binary | Relation | Operator | Punctuation | Opening))
        || matches!(next, None | Some(Binary | Relation | Punctuation | Closing));
    if unary { Some(Ordinary) } else { role }
}

fn next_significant_role(nodes: &[Node]) -> Option<Role> {
    nodes.iter().find(|node| !matches!(node, Node::Space(_))).map(|node| node_role(node).unwrap_or(Role::Ordinary))
}

fn simple_text(node: &Node) -> Option<String> {
    match node {
        Node::Symbol { value, .. } | Node::Text(value) | Node::Operator { value, .. } => Some(value.clone()),
        Node::Row(body) => body.iter().map(simple_text).collect(),
        _ => None,
    }
}

fn with_variant(context: &Context, variant: Variant) -> Context {
    let mut context = context.clone();
    context.variant = Some(variant);
    match variant {
        Variant::Bold => context.style.bold = true,
        Variant::Italic => context.style.italic = true,
        _ => {}
    }
    context
}

fn apply_variant(value: &str, variant: Option<Variant>) -> String {
    // The first capital, first small letter, and first digit of each alphabet's Unicode block.
    let (capital, small, digit, exceptions): (u32, u32, Option<u32>, &[(char, char)]) = match variant {
        Some(Variant::DoubleStruck) => (0x1d538, 0x1d552, Some(0x1d7d8), DOUBLE_STRUCK),
        Some(Variant::Script) => (0x1d49c, 0x1d4b6, None, SCRIPT),
        Some(Variant::Fraktur) => (0x1d504, 0x1d51e, None, FRAKTUR),
        Some(Variant::Sans) => (0x1d5a0, 0x1d5ba, Some(0x1d7e2), &[]),
        Some(Variant::Monospace) => (0x1d670, 0x1d68a, Some(0x1d7f6), &[]),
        _ => return value.to_owned(),
    };
    value
        .chars()
        .map(|char| {
            if let Some((_, exception)) = exceptions.iter().find(|(from, _)| *from == char) {
                return *exception;
            }
            let code = char as u32;
            let mapped = match char {
                'A'..='Z' => Some(capital + code - 'A' as u32),
                'a'..='z' => Some(small + code - 'a' as u32),
                '0'..='9' => digit.map(|digit| digit + code - '0' as u32),
                _ => None,
            };
            mapped.and_then(char::from_u32).unwrap_or(char)
        })
        .collect()
}

/// Terminal width in cells, including wide and zero-width graphemes. A control character takes none, as
/// `string-width` counts it, so a line break or tab in `\text{}` cannot split a row.
pub fn cell_width(value: &str) -> i32 {
    if value.starts_with(char::is_control) {
        return 0;
    }
    super::unicode_width::str_width(value) as i32
}

const SUPERSCRIPTS: &[(char, char)] = &[
    ('0', '⁰'),
    ('1', '¹'),
    ('2', '²'),
    ('3', '³'),
    ('4', '⁴'),
    ('5', '⁵'),
    ('6', '⁶'),
    ('7', '⁷'),
    ('8', '⁸'),
    ('9', '⁹'),
    ('+', '⁺'),
    ('-', '⁻'),
    ('=', '⁼'),
    ('(', '⁽'),
    (')', '⁾'),
    ('n', 'ⁿ'),
    ('i', 'ⁱ'),
];

const SUBSCRIPTS: &[(char, char)] = &[
    ('0', '₀'),
    ('1', '₁'),
    ('2', '₂'),
    ('3', '₃'),
    ('4', '₄'),
    ('5', '₅'),
    ('6', '₆'),
    ('7', '₇'),
    ('8', '₈'),
    ('9', '₉'),
    ('+', '₊'),
    ('-', '₋'),
    ('=', '₌'),
    ('(', '₍'),
    (')', '₎'),
    ('a', 'ₐ'),
    ('e', 'ₑ'),
    ('h', 'ₕ'),
    ('i', 'ᵢ'),
    ('j', 'ⱼ'),
    ('k', 'ₖ'),
    ('l', 'ₗ'),
    ('m', 'ₘ'),
    ('n', 'ₙ'),
    ('o', 'ₒ'),
    ('p', 'ₚ'),
    ('r', 'ᵣ'),
    ('s', 'ₛ'),
    ('t', 'ₜ'),
    ('u', 'ᵤ'),
    ('v', 'ᵥ'),
    ('x', 'ₓ'),
];

/// Additional superscripts allowed in inline math.
const INLINE_SUPERSCRIPTS: &[(char, char)] = &[
    ('a', 'ᵃ'),
    ('b', 'ᵇ'),
    ('c', 'ᶜ'),
    ('d', 'ᵈ'),
    ('e', 'ᵉ'),
    ('f', 'ᶠ'),
    ('g', 'ᵍ'),
    ('h', 'ʰ'),
    ('j', 'ʲ'),
    ('k', 'ᵏ'),
    ('l', 'ˡ'),
    ('m', 'ᵐ'),
    ('o', 'ᵒ'),
    ('p', 'ᵖ'),
    ('r', 'ʳ'),
    ('s', 'ˢ'),
    ('t', 'ᵗ'),
    ('u', 'ᵘ'),
    ('v', 'ᵛ'),
    ('w', 'ʷ'),
    ('x', 'ˣ'),
    ('y', 'ʸ'),
    ('z', 'ᶻ'),
    ('A', 'ᴬ'),
    ('B', 'ᴮ'),
    ('D', 'ᴰ'),
    ('E', 'ᴱ'),
    ('G', 'ᴳ'),
    ('H', 'ᴴ'),
    ('I', 'ᴵ'),
    ('J', 'ᴶ'),
    ('K', 'ᴷ'),
    ('L', 'ᴸ'),
    ('M', 'ᴹ'),
    ('N', 'ᴺ'),
    ('O', 'ᴼ'),
    ('P', 'ᴾ'),
    ('R', 'ᴿ'),
    ('T', 'ᵀ'),
    ('U', 'ᵁ'),
    ('V', 'ⱽ'),
    ('W', 'ᵂ'),
    ('α', 'ᵅ'),
    ('β', 'ᵝ'),
    ('γ', 'ᵞ'),
    ('δ', 'ᵟ'),
    ('ε', 'ᵋ'),
    ('θ', 'ᶿ'),
    ('ι', 'ᶥ'),
    ('ϕ', 'ᵠ'),
    ('φ', 'ᵠ'),
    ('χ', 'ᵡ'),
    ('′', '′'),
];

/// Additional subscripts allowed in inline math.
const INLINE_SUBSCRIPTS: &[(char, char)] = &[('β', 'ᵦ'), ('γ', 'ᵧ'), ('ρ', 'ᵨ'), ('ϕ', 'ᵩ'), ('φ', 'ᵩ'), ('χ', 'ᵪ')];

const DOUBLE_STRUCK: &[(char, char)] =
    &[('C', 'ℂ'), ('H', 'ℍ'), ('N', 'ℕ'), ('P', 'ℙ'), ('Q', 'ℚ'), ('R', 'ℝ'), ('Z', 'ℤ')];

const SCRIPT: &[(char, char)] = &[
    ('B', 'ℬ'),
    ('E', 'ℰ'),
    ('F', 'ℱ'),
    ('H', 'ℋ'),
    ('I', 'ℐ'),
    ('L', 'ℒ'),
    ('M', 'ℳ'),
    ('R', 'ℛ'),
    ('e', 'ℯ'),
    ('g', 'ℊ'),
    ('o', 'ℴ'),
];

const FRAKTUR: &[(char, char)] = &[('C', 'ℭ'), ('H', 'ℌ'), ('I', 'ℑ'), ('R', 'ℜ'), ('Z', 'ℨ')];

}

pub mod inline {
//! Inline math lowers stacked structures to a single row before layout.


use super::layout::{self, Layout, Options};
use super::parse::{self, Accent, Environment, Limits, Node, ParseError, Role};

/// Lays out `source` as inline math on one row.
pub fn render(source: &str) -> Result<Layout, ParseError> {
    super::check_source(source)?;
    let node = linear(parse::parse(source)?);
    let options = Options { display: false, inline: true, ..Options::default() };
    let layout = layout::layout(&node, &options)
        .ok_or_else(|| super::fail(format!("LaTeX layout exceeds the {}-cell limit", layout::MAX_CELLS)))?;
    if layout.height != 1 || layout.width == 0 {
        return Err(super::fail("Inline math needs one non-empty row".into()));
    }
    Ok(layout)
}

/// `node` with nothing that takes more than one row.
pub fn linear(node: Node) -> Node {
    match node {
        Node::Row(body) => Node::Row(body.into_iter().map(linear).collect()),
        Node::Fraction { numerator, denominator, bar: true, .. } => {
            Node::Row(vec![group(linear(*numerator)), symbol("/"), group(linear(*denominator))])
        }
        Node::Fraction { numerator, denominator, bar: false, .. } => {
            Node::Row(vec![linear(*numerator), Node::Space(1), linear(*denominator)])
        }
        Node::Root { body, index } => Node::Row(vec![radical(index.map(|index| linear(*index))), group(linear(*body))]),
        Node::Scripts { base, superscript, subscript } => {
            scripts(linear(*base), superscript.map(|node| linear(*node)), subscript.map(|node| linear(*node)))
        }
        Node::OverUnder { base, over, under } => {
            scripts(linear(*base), over.map(|node| linear(*node)), under.map(|node| linear(*node)))
        }
        Node::Delimited { left, body, right } => Node::Delimited { left, body: Box::new(linear(*body)), right },
        Node::Matrix { rows, environment, .. } => matrix(rows, environment),
        Node::Brace { body, .. } => linear(*body),
        Node::Accent { accent, body } => marked(&body, mark(accent, &body))
            .unwrap_or_else(|| Node::Row(vec![group(linear(*body)), symbol(spacing(accent))])),
        Node::Variant { variant, body } => Node::Variant { variant, body: Box::new(linear(*body)) },
        Node::Color { color, body } => Node::Color { color, body: Box::new(linear(*body)) },
        Node::Operator { value, .. } => Node::Operator { value, limits: Limits::Never },
        node @ (Node::Symbol { .. } | Node::Text(_) | Node::Space(_)) => node,
    }
}

fn scripts(base: Node, superscript: Option<Node>, subscript: Option<Node>) -> Node {
    let compact = |node: &Option<Node>, superscript: bool| {
        node.as_ref().is_none_or(|node| layout::script_text(node, superscript, true).is_some())
    };
    if compact(&superscript, true) && compact(&subscript, false) {
        return Node::Scripts {
            base: Box::new(base),
            superscript: superscript.map(Box::new),
            subscript: subscript.map(Box::new),
        };
    }
    let mut row = vec![base];
    for (mark, script) in [("_", subscript), ("^", superscript)] {
        if let Some(script) = script {
            // Punctuation, so no space comes between an operator and its scripts.
            row.extend([Node::Symbol { value: mark.into(), role: Some(Role::Punctuation) }, group(script)]);
        }
    }
    Node::Row(row)
}

fn radical(index: Option<Node>) -> Node {
    let Some(index) = index else { return symbol("√") };
    match layout::script_text(&index, true, true).as_deref() {
        Some("³") => symbol("∛"),
        Some("⁴") => symbol("∜"),
        Some(index) => symbol(&format!("{index}√")),
        None => Node::Row(vec![group(index), symbol("√")]),
    }
}

fn matrix(rows: Vec<Vec<Node>>, environment: Environment) -> Node {
    let aligned =
        matches!(environment, Environment::Aligned | Environment::Align | Environment::Gathered | Environment::Gather);
    let mut body = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            body.extend([Node::Symbol { value: ";".into(), role: Some(Role::Punctuation) }, Node::Space(1)]);
        }
        for (column, cell) in row.into_iter().enumerate() {
            if column > 0 && !aligned {
                body.extend([Node::Symbol { value: ",".into(), role: Some(Role::Punctuation) }, Node::Space(1)]);
            }
            // Aligned cells are one row split at `&`: their atoms space across the split.
            match linear(cell) {
                Node::Row(atoms) if aligned => body.extend(atoms),
                cell => body.push(cell),
            }
        }
    }
    let delimiters = match environment {
        Environment::Pmatrix => Some(("(", ")")),
        Environment::Bmatrix => Some(("[", "]")),
        Environment::BigBmatrix => Some(("{", "}")),
        Environment::Vmatrix => Some(("│", "│")),
        Environment::BigVmatrix => Some(("║", "║")),
        Environment::Cases => Some(("{", "")),
        _ => None,
    };
    let body = Node::Row(body);
    match delimiters {
        Some((left, right)) => Node::Delimited { left: left.into(), body: Box::new(body), right: right.into() },
        None => body,
    }
}

/// `node` in parentheses when it is several atoms, so `/`, `^` and `√` take all of it.
fn group(node: Node) -> Node {
    let several = match &node {
        Node::Row(body) => body.iter().filter(|node| !matches!(node, Node::Space(_))).count() > 1,
        Node::Variant { body, .. } | Node::Color { body, .. } => matches!(**body, Node::Row(_)),
        _ => false,
    };
    if several {
        return Node::Delimited { left: "(".into(), body: Box::new(node), right: ")".into() };
    }
    node
}

fn symbol(value: &str) -> Node {
    Node::Symbol { value: value.into(), role: Some(Role::Ordinary) }
}

fn marked(node: &Node, mark: char) -> Option<Node> {
    let marks = |text: &str| super::grapheme::graphemes(text).map(|grapheme| format!("{grapheme}{mark}")).collect::<String>();
    Some(match node {
        Node::Symbol { value, role } => Node::Symbol { value: marks(value), role: *role },
        Node::Text(value) => Node::Text(marks(value)),
        Node::Row(body) => Node::Row(body.iter().map(|node| marked(node, mark)).collect::<Option<_>>()?),
        Node::Variant { variant, body } => Node::Variant { variant: *variant, body: Box::new(marked(body, mark)?) },
        Node::Color { color, body } => Node::Color { color: color.clone(), body: Box::new(marked(body, mark)?) },
        _ => return None,
    })
}

/// The combining mark of `accent`: a macron over one grapheme, an overline over several.
fn mark(accent: Accent, body: &Node) -> char {
    match accent {
        Accent::Hat | Accent::Widehat => '\u{302}',
        Accent::Bar if matches!(body, Node::Symbol { value, .. } if super::grapheme::graphemes(value).count() == 1) => '\u{304}',
        Accent::Bar | Accent::Overline => '\u{305}',
        Accent::Underline => '\u{332}',
        Accent::Vec => '\u{20d7}',
        Accent::Tilde => '\u{303}',
        Accent::Dot => '\u{307}',
        Accent::Ddot => '\u{308}',
    }
}

fn spacing(accent: Accent) -> &'static str {
    match accent {
        Accent::Hat | Accent::Widehat => "^",
        Accent::Bar | Accent::Overline => "‾",
        Accent::Underline => "_",
        Accent::Vec => "→",
        Accent::Tilde => "~",
        Accent::Dot => "˙",
        Accent::Ddot => "¨",
    }
}

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_fractions_integrals_roots_matrices_and_inline_unicode() {
        let Ok(frac) = render_latex_unicode(r"\frac{a+b}{c+d}") else {
            panic!("expected fraction layout");
        };
        assert!(frac.contains("a + b"));
        assert!(frac.contains("c + d"));
        assert!(frac.contains('─'));

        let Ok(inline_frac) = render_latex_inline(r"\frac{a+b}{c}") else {
            panic!("expected inline fraction");
        };
        assert!(!inline_frac.contains('\n'));
        assert!(inline_frac.contains('/'));

        let Ok(sqrt) = render_latex_unicode(r"\sqrt{x^2 + y^2}") else {
            panic!("expected sqrt layout");
        };
        assert!(sqrt.contains('√') || sqrt.contains('╲'));

        let Ok(mat) = render_latex_unicode(r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}") else {
            panic!("expected matrix layout");
        };
        assert!(mat.contains('1') && mat.contains('4'));

        let Some(colored) = inline_line(r"\textcolor{red}{x} + \textcolor{#0f0}{y}") else {
            panic!("expected inline colored line");
        };
        assert!(colored.iter().any(|s| s.fg == Some(TextColor::Rgba(Rgba::rgb(255, 0, 0)))));
        assert!(colored.iter().any(|s| s.fg == Some(TextColor::Rgba(Rgba::rgb(0, 255, 0)))));
    }

    #[test]
    fn renders_valid_xml_escaped_svg_for_display_and_inline() {
        let Ok(svg) = render_latex_svg(r"\frac{x < y}{a > b}") else {
            panic!("expected display svg");
        };
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains("data-latex-mode=\"display\""));
        assert!(svg.contains("&lt;") && svg.contains("&gt;"));

        let inline_opts = SvgOptions {
            display: false,
            ..SvgOptions::default()
        };
        let Ok(inline_svg) = render_latex_svg_with(r"E = mc^2", &inline_opts) else {
            panic!("expected inline svg");
        };
        assert!(inline_svg.contains("data-latex-mode=\"inline\""));
        assert!(inline_svg.contains('²'));
    }

    #[test]
    fn enforces_source_limits_and_incomplete_streaming_mode() {
        assert!(render("").is_err());
        assert!(render(&"x".repeat(MAX_SOURCE_BYTES + 1)).is_err());
        let Ok(max_ok) = render(&"x".repeat(MAX_SOURCE_BYTES)) else {
            panic!("4096 bytes should succeed");
        };
        assert_eq!(max_ok.width, MAX_SOURCE_BYTES);

        let incomplete = Mode {
            incomplete: true,
            ..Mode::default()
        };
        let Ok(partial) = render_mode(r"\frac{a+b}{", &Options::default(), incomplete) else {
            panic!("incomplete mode should tolerate trailing open brace");
        };
        assert!(partial.width > 0);
    }
}