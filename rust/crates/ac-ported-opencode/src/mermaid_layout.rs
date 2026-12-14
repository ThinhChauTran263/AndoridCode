//! Pure-Rust port of OpenCode's Mermaid diagram parser, layout engine, Unicode
//! canvas renderer, and pure-Rust SVG renderer (`flowchart`, `sequenceDiagram`,
//! `stateDiagram-v2`, `timeline`, `gitGraph`, `gantt`).

#![forbid(unsafe_code)]
// Bounds checks keep TS's inclusive `right = left + width - 1` form, so each condition reads as its source.
#![allow(clippy::int_plus_one)]

pub mod core;
pub mod flowchart;
pub mod gantt;
pub mod gitgraph;
mod grapheme;
pub mod ordered_map;
mod palette;
mod render;
pub mod sequence;
pub mod state;
mod svg;
pub mod timeline;

use regex::Regex;

pub use palette::{Palette, PaletteInput, Rgba};
pub use render::{Diagram, Rendered, Run, render};
pub use svg::{SvgOptions, diagram_to_svg};

pub(crate) fn compile_regex(pattern: &str) -> Regex {
    let Ok(re) = Regex::new(pattern) else {
        panic!("invalid built-in mermaid regex: {pattern}");
    };
    re
}

/// Supported Mermaid diagram kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Flowchart,
    Sequence,
    State,
    Timeline,
    GitGraph,
    Gantt,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Flowchart => "flowchart",
            Self::Sequence => "sequence",
            Self::State => "state",
            Self::Timeline => "timeline",
            Self::GitGraph => "gitGraph",
            Self::Gantt => "gantt",
        }
    }
}

/// An otherwise valid diagram contains syntax this renderer does not support.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub kind: Kind,
    /// 1-based line number.
    pub line: usize,
    pub source: String,
    pub reason: String,
}

impl SyntaxError {
    pub fn new(kind: Kind, line: usize, source: &str, reason: &str) -> Self {
        Self {
            kind,
            line,
            source: source.to_string(),
            reason: reason.to_string(),
        }
    }

    pub fn unsupported(kind: Kind, line: usize, source: &str) -> Self {
        Self::new(kind, line, source, "Unsupported syntax")
    }
}

impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} in {} diagram at line {}: \"{}\"",
            self.reason,
            self.kind.name(),
            self.line,
            self.source
        )
    }
}

/// Detects the diagram kind from its first meaningful line.
pub fn detect(content: &str) -> Option<Kind> {
    if flowchart::parser::is_flowchart(content) {
        return Some(Kind::Flowchart);
    }
    if gantt::is_gantt(content) {
        return Some(Kind::Gantt);
    }
    if gitgraph::is_gitgraph(content) {
        return Some(Kind::GitGraph);
    }
    if sequence::parser::is_sequence(content) {
        return Some(Kind::Sequence);
    }
    if state::parser::is_state(content) {
        return Some(Kind::State);
    }
    if timeline::is_timeline(content) {
        return Some(Kind::Timeline);
    }
    None
}

/// Flattens a laid-out `Diagram` into a plain multi-line Unicode string.
pub fn diagram_to_unicode(diagram: &Diagram) -> String {
    diagram
        .lines
        .iter()
        .map(|row| row.iter().map(|run| run.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Renders Mermaid source into plain multi-line Unicode art at the given column width.
/// Falls back to a valid streaming prefix if only the final trailing line is incomplete.
pub fn render_mermaid_unicode(source: &str, width: u16) -> Result<String, String> {
    let palette = Palette::default_dark();
    match render(source, width, &palette) {
        Rendered::Diagram(diagram) | Rendered::Syntax { prefix: Some(diagram), .. } => {
            Ok(diagram_to_unicode(&diagram))
        }
        Rendered::Code => Err("Mermaid diagram is unrecognized or exceeds canvas limits".into()),
        Rendered::Syntax { kind, prefix: None } => {
            Err(format!("Unsupported syntax in {} diagram", kind.name()))
        }
    }
}

/// Renders Mermaid source into a deterministic, self-contained SVG using default dark palette.
pub fn render_mermaid_svg(source: &str, width: u16) -> Result<String, String> {
    render_mermaid_svg_with(source, width, &Palette::default_dark(), &SvgOptions::default())
}

/// Renders Mermaid source into a deterministic, self-contained SVG with explicit palette and options.
pub fn render_mermaid_svg_with(
    source: &str,
    width: u16,
    palette: &Palette,
    options: &SvgOptions,
) -> Result<String, String> {
    match render(source, width, palette) {
        Rendered::Diagram(diagram) | Rendered::Syntax { prefix: Some(diagram), .. } => {
            Ok(diagram_to_svg(&diagram, palette, options))
        }
        Rendered::Code => Err("Mermaid diagram is unrecognized or exceeds canvas limits".into()),
        Rendered::Syntax { kind, prefix: None } => {
            Err(format!("Unsupported syntax in {} diagram", kind.name()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_and_renders_all_six_diagram_kinds_unicode_and_svg() {
        let samples = [
            (Kind::Flowchart, "flowchart LR\n  A[Start] --> B[End]"),
            (Kind::Sequence, "sequenceDiagram\n  Alice->>Bob: Hello\n  Bob-->>Alice: Hi"),
            (Kind::State, "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Running: start"),
            (Kind::Timeline, "timeline\n  title Roadmap\n  2026 : Alpha : Beta"),
            (Kind::GitGraph, "gitGraph\n  commit id: \"init\"\n  branch feat\n  checkout feat\n  commit id: \"work\""),
            (Kind::Gantt, "gantt\n  title Plan\n  dateFormat YYYY-MM-DD\n  section Build\n  Task A :a1, 2026-01-01, 3d"),
        ];

        for (expected_kind, src) in samples {
            assert_eq!(detect(src), Some(expected_kind));
            let Ok(unicode) = render_mermaid_unicode(src, 100) else {
                panic!("expected unicode render for {:?}", expected_kind);
            };
            assert!(!unicode.trim().is_empty());

            let Ok(svg) = render_mermaid_svg(src, 100) else {
                panic!("expected svg render for {:?}", expected_kind);
            };
            assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
            assert!(svg.ends_with("</svg>"));
            assert!(svg.contains(&format!("data-mermaid-kind=\"{}\"", expected_kind.name())));
        }
    }

    #[test]
    fn streaming_prefix_fallback_and_xml_escaping_work() {
        let partial = "flowchart LR\n  A[Alpha & <Beta>] --> B[Done]\n  C((unclosed";
        let Ok(unicode) = render_mermaid_unicode(partial, 100) else {
            panic!("expected prefix fallback");
        };
        assert!(unicode.contains("Alpha & <Beta>"));

        let Ok(svg) = render_mermaid_svg(partial, 100) else {
            panic!("expected svg prefix fallback");
        };
        assert!(svg.contains("Alpha &amp; &lt;Beta&gt;"));
    }

    #[test]
    fn hostile_diagrams_terminate_safely() {
        let palette = Palette::default_dark();
        let cyclic = "flowchart LR\n  subgraph Y\n    subgraph X\n      A\n    end\n  end\n  subgraph X\n    subgraph Y\n      B\n    end\n  end";
        assert!(matches!(render(cyclic, 120, &palette), Rendered::Syntax { .. }));

        let self_nested_state = "stateDiagram-v2\n  state X {\n    state X {\n      A --> B\n    }\n  }";
        assert!(matches!(render(self_nested_state, 120, &palette), Rendered::Syntax { .. }));

        let huge_gantt = "gantt\n  dateFormat x\n  a :t1, 1e300, 1e300";
        assert!(matches!(render(huge_gantt, 120, &palette), Rendered::Diagram(_)));
    }
}
