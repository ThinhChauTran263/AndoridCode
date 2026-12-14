//! Pure-Rust SVG renderer for laid-out Mermaid diagrams.

use std::fmt::Write as _;

use super::core::text;
use super::flowchart::drawing::{bold as attr_bold, italic as attr_italic};
use super::palette::{Palette, Rgba};
use super::render::Diagram;

/// Layout and typography configuration for SVG output.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgOptions {
    pub font_family: String,
    pub font_size: f64,
    pub cell_width: f64,
    pub cell_height: f64,
    pub padding_x: f64,
    pub padding_y: f64,
    pub border_radius: f64,
    pub include_background: bool,
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            font_family: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace"
                .to_string(),
            font_size: 14.0,
            cell_width: 8.4,
            cell_height: 18.0,
            padding_x: 16.0,
            padding_y: 14.0,
            border_radius: 8.0,
            include_background: true,
        }
    }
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

/// Renders a laid-out `Diagram` into a deterministic, self-contained `<svg>` document.
pub fn diagram_to_svg(diagram: &Diagram, palette: &Palette, options: &SvgOptions) -> String {
    let cols: i32 = diagram
        .lines
        .iter()
        .map(|row| row.iter().map(|run| text::width(&run.text)).sum::<i32>())
        .max()
        .unwrap_or(1)
        .max(1);
    let rows = diagram.lines.len().max(1);

    let width = f64::from(cols) * options.cell_width + options.padding_x * 2.0;
    let height = (rows as f64) * options.cell_height + options.padding_y * 2.0;
    let baseline_offset = options.cell_height * 0.78;
    let bold_flag = attr_bold();
    let italic_flag = attr_italic();

    let mut svg = String::with_capacity(rows * 160 + 512);
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.1} {height:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" role=\"img\" data-mermaid-kind=\"{}\">",
        diagram.kind.name()
    );

    if options.include_background {
        let _ = write!(
            svg,
            "<rect x=\"0\" y=\"0\" width=\"{width:.1}\" height=\"{height:.1}\" rx=\"{:.1}\" fill=\"{}\"/>",
            options.border_radius,
            palette.background.to_css()
        );
    }

    // Background fills for shaded runs (labels, notes, fragment badges).
    for (row_idx, row) in diagram.lines.iter().enumerate() {
        let y = options.padding_y + (row_idx as f64) * options.cell_height;
        let mut col = 0i32;
        for run in row {
            let run_cols = text::width(&run.text);
            if let Some(bg) = run.bg
                && run_cols > 0
            {
                let x = options.padding_x + f64::from(col) * options.cell_width;
                let w = f64::from(run_cols) * options.cell_width;
                let _ = write!(
                    svg,
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{:.1}\" fill=\"{}\"/>",
                    options.cell_height,
                    bg.to_css()
                );
            }
            col += run_cols;
        }
    }

    // Text runs with exact palette foreground colors and bold/italic attributes.
    let mut escaped_font = String::new();
    escape_xml(&options.font_family, &mut escaped_font);
    let _ = write!(
        svg,
        "<g font-family=\"{escaped_font}\" font-size=\"{:.1}\" xml:space=\"preserve\">",
        options.font_size
    );

    for (row_idx, row) in diagram.lines.iter().enumerate() {
        let y = options.padding_y + (row_idx as f64) * options.cell_height + baseline_offset;
        let mut col = 0i32;
        for run in row {
            let run_cols = text::width(&run.text);
            if !run.text.trim().is_empty() {
                let x = options.padding_x + f64::from(col) * options.cell_width;
                let fg: Rgba = run.fg.unwrap_or(palette.text);
                let _ = write!(
                    svg,
                    "<text x=\"{x:.1}\" y=\"{y:.1}\" fill=\"{}\"",
                    fg.to_css()
                );
                if (run.attributes & bold_flag) != 0 {
                    svg.push_str(" font-weight=\"700\"");
                }
                if (run.attributes & italic_flag) != 0 {
                    svg.push_str(" font-style=\"italic\"");
                }
                svg.push('>');
                escape_xml(&run.text, &mut svg);
                svg.push_str("</text>");
            }
            col += run_cols;
        }
    }

    svg.push_str("</g></svg>");
    svg
}
