//! Wave C/D OpenCode engine parity integration tests covering all 5 ported modules:
//! `patchmark`, `formatter_match`, `activity_calendar`, `latex_render`, and `mermaid_layout`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ac_ported_opencode::activity_calendar::{
    ActivityCalendarInput, ActivityDay, ActivityMonth, activity_calendar_json,
    activity_calendar_utc, activity_calendar_with_offset,
};
use ac_ported_opencode::formatter_match::{
    CommandProbeResult, FormatterConfigEntry, FormatterConfigLayer, ProbeEnv, builtin_catalog,
    evaluate_builtin_command, formatters_for_extension, has_dependency, has_record_key,
    match_formatters, path_extension, resolve_config_layers, substitute_file_placeholder,
};
use ac_ported_opencode::latex_render::{
    self, Mode as LatexMode, Options as LatexOptions, Rgba as LatexRgba, SvgOptions as LatexSvgOptions,
    TextColor,
};
use ac_ported_opencode::mermaid_layout::{
    self, Kind as MermaidKind, Palette as MermaidPalette, Rendered as MermaidRendered,
    SvgOptions as MermaidSvgOptions,
};
use ac_ported_opencode::patchmark::{
    BlockKind, BlockPatch, BlockStatus, HtmlRenderOptions, InlineNode, MathDelimiter,
    PendingMarkerSplit, StreamOptions, TailHeal, apply_tail_heal, compute_tail_heal,
    create_markdown_stream, decode_code_point, decode_entity, escape_html,
    filter_disallowed_raw_html, heal_streaming_inline, heal_streaming_markdown, match_task,
    normalize_uri, render_block_kind_to_html, render_blocks_to_html, split_pending_marker,
    split_table_row, unescape_pipes, unescape_string,
};
use serde_json::json;

#[test]
fn patchmark_streaming_healer_and_end_to_end_pipeline() {
    // 1. Tail healer parity (emphasis, links, images, code spans, math, dangling markers)
    assert_eq!(
        compute_tail_heal("Hello **world"),
        TailHeal {
            strip: 0,
            append: "**".into(),
        }
    );
    assert_eq!(
        apply_tail_heal("Hello **world", &compute_tail_heal("Hello **world")),
        "Hello **world**"
    );
    assert_eq!(heal_streaming_inline("Hello **"), "Hello **");
    assert_eq!(heal_streaming_inline("Hello **`"), "Hello");
    assert_eq!(
        heal_streaming_inline("Check [guide](https://example.org/part"),
        "Check guide"
    );
    assert_eq!(
        heal_streaming_inline("![diagram](https://example.org/fig.png"),
        ""
    );
    assert_eq!(
        heal_streaming_inline("Value $x_1 + y_2$ and `code"),
        "Value $x_1 + y_2$ and `code`"
    );
    assert_eq!(
        heal_streaming_markdown("```ts\nconst x = 1;"),
        "```ts\nconst x = 1;\n```"
    );
    assert_eq!(
        split_pending_marker("Intro\n\n###"),
        PendingMarkerSplit {
            visible: "Intro\n\n".into(),
            held: "###".into(),
        }
    );

    // 2. Entities, URI normalization, table split, task matcher, HTML filtering
    assert_eq!(decode_code_point(128), "€");
    assert_eq!(decode_entity("&copy;"), "©");
    assert_eq!(decode_entity("&#x221E;"), "∞");
    assert_eq!(unescape_string("\\[a\\] &amp; &lt;b&gt;"), "[a] & <b>");
    assert_eq!(
        normalize_uri("https://example.com/my file/%20/π"),
        "https://example.com/my%20file/%20/%CF%80"
    );
    assert_eq!(split_table_row("| A | B\\|C | D |"), vec!["A", "B\\|C", "D"]);
    assert_eq!(unescape_pipes("B\\|C"), "B|C");
    let Some(task) = match_task("[X] Ship it") else {
        panic!("expected task match");
    };
    assert!(task.checked);
    assert_eq!(task.rest, "Ship it");
    assert_eq!(escape_html("<a \"&\">"), "&lt;a &quot;&amp;&quot;&gt;");
    assert_eq!(
        filter_disallowed_raw_html("<SCRIPT>boom()</SCRIPT><b>ok</b>"),
        "&lt;SCRIPT>boom()&lt;/SCRIPT><b>ok</b>"
    );

    // 3. Full streaming session: setext heading + lazy blockquote + mermaid + math + table + late ref
    let mut stream = create_markdown_stream(StreamOptions {
        render_html: true,
        ..StreamOptions::default()
    });
    let f1 = stream.append("Title\n===\n\nRead [spec][s].\n\n> quoted\nlazy line\n\n```mermaid\nflowchart LR\n  A --> B\n");
    assert_eq!(f1.blocks[0].status, BlockStatus::Settled);
    assert!(matches!(
        &f1.blocks[3].kind,
        BlockKind::Mermaid { complete: false, .. }
    ));

    let f2 = stream.append("```\n\n| K | V |\n|---|---|\n| 1 | **two\n");
    assert!(matches!(
        &f2.blocks[3].kind,
        BlockKind::Mermaid { complete: true, .. }
    ));
    assert!(matches!(&f2.blocks[4].kind, BlockKind::Table { rows, .. } if rows.len() == 1));

    let f3 = stream.append("\n$$\n\\frac{a}{b}\n$$\n\n[s]: https://example.org/spec\n");
    let done = stream.finalize();
    assert!(
        f3.patches
            .iter()
            .any(|p| matches!(p, BlockPatch::Replace { id, .. } if *id == f1.blocks[1].id))
    );
    let html = render_blocks_to_html(&done.blocks, None);
    assert!(html.contains("<h1>Title</h1>"));
    assert!(html.contains("href=\"https://example.org/spec\""));
    assert!(html.contains("<blockquote>\n<p>quoted\nlazy line</p>\n</blockquote>"));
    assert!(html.contains("class=\"language-mermaid\""));
    assert!(html.contains("class=\"math-block\""));

    // Direct HTML rendering parity with GFM script filtering
    let raw_html_block = BlockKind::HtmlBlock {
        raw: "<iframe src=\"x\"></iframe>".into(),
    };
    let gfm_opts = HtmlRenderOptions { gfm: true, math: true };
    assert_eq!(
        render_block_kind_to_html(&raw_html_block, Some(&gfm_opts)),
        "&lt;iframe src=\"x\">&lt;/iframe>\n"
    );
    assert!(matches!(
        &done.blocks[5].kind,
        BlockKind::Math {
            delimiter: MathDelimiter::DoubleDollar,
            complete: true,
            ..
        }
    ));
    let _ = InlineNode::Br;
}

#[test]
fn formatter_match_26_builtin_catalog_and_layered_resolution() {
    let catalog = builtin_catalog();
    assert_eq!(catalog.len(), 26);

    // Every single built-in resolves cleanly when its environment prerequisites are met.
    let full_env = json!({
        "executables": {
            "gofmt": "/bin/gofmt",
            "mix": "/bin/mix",
            "zig": "/bin/zig",
            "clang-format": "/bin/clang-format",
            "ktlint": "/bin/ktlint",
            "ruff": "/bin/ruff",
            "air": "/bin/air",
            "uv": "/bin/uv",
            "rubocop": "/bin/rubocop",
            "standardrb": "/bin/standardrb",
            "htmlbeautifier": "/bin/htmlbeautifier",
            "dart": "/bin/dart",
            "ocamlformat": "/bin/ocamlformat",
            "terraform": "/bin/terraform",
            "latexindent": "/bin/latexindent",
            "gleam": "/bin/gleam",
            "shfmt": "/bin/shfmt",
            "nixfmt": "/bin/nixfmt",
            "rustfmt": "/bin/rustfmt",
            "ormolu": "/bin/ormolu",
            "cljfmt": "/bin/cljfmt",
            "dfmt": "/bin/dfmt"
        },
        "npmBins": {
            "prettier": "/repo/node_modules/.bin/prettier",
            "oxfmt": "/repo/node_modules/.bin/oxfmt",
            "@biomejs/biome": "/repo/node_modules/.bin/biome"
        },
        "foundUp": {
            "package.json": ["/repo/package.json"],
            "biome.json": ["/repo/biome.json"],
            ".clang-format": ["/repo/.clang-format"],
            "pyproject.toml": ["/repo/pyproject.toml"],
            ".ocamlformat": ["/repo/.ocamlformat"],
            "composer.json": ["/repo/composer.json"]
        },
        "jsonFiles": {
            "/repo/package.json": {
                "dependencies": { "prettier": "^3.0.0" },
                "devDependencies": { "oxfmt": "^0.1.0" }
            },
            "/repo/composer.json": {
                "require": { "laravel/pint": "^1.15" }
            }
        },
        "textFiles": {
            "/repo/pyproject.toml": "[tool.ruff]\n"
        },
        "commandProbes": {
            "air --help": { "exitCode": 0, "stdout": "Air: An R language formatter\n" },
            "uv format --help": { "exitCode": 0, "stdout": "Format Python files\n" }
        }
    });

    for item in &catalog {
        let Ok(cmd) = evaluate_builtin_command(&item.name, &full_env) else {
            panic!("failed evaluating {}", item.name);
        };
        assert!(
            cmd.is_array(),
            "expected built-in {} to be enabled, got {cmd}",
            item.name
        );
    }

    // Extension matching & case sensitivity
    assert_eq!(path_extension("src/App.tsx"), ".tsx");
    assert_eq!(path_extension(".prettierrc"), "");
    assert_eq!(path_extension("Makefile"), "");
    assert_eq!(path_extension("a.b.MATCH"), ".MATCH");
    assert_eq!(
        formatters_for_extension(".tsx"),
        vec!["oxfmt", "prettier", "biome"]
    );
    assert_eq!(formatters_for_extension(".C"), vec!["clang-format"]);
    assert_eq!(formatters_for_extension(".R"), vec!["air"]);

    // Dependency helpers + placeholder expansion
    let pkg = json!({ "devDependencies": { "prettier": "3" } });
    assert!(has_dependency(&pkg, "prettier"));
    assert!(!has_dependency(&pkg, "biome"));
    assert!(has_record_key(&pkg, "devDependencies", "prettier"));
    assert_eq!(
        substitute_file_placeholder(&["fmt".into(), "$FILE".into()], "/tmp/a$&b.rs"),
        vec!["fmt", "/tmp/a$&b.rs"]
    );

    // Layered config precedence (boolean resets lower layers, object merges env by key)
    let layers_json = json!([
        { "rustfmt": { "environment": { "A": "1", "B": "1" } } },
        true,
        { "rustfmt": { "environment": { "B": "2" } } }
    ]);
    let Ok(resolved) = resolve_config_layers(&layers_json) else {
        panic!("expected resolved layers");
    };
    assert_eq!(resolved["rustfmt"]["environment"], json!({ "B": "2" }));

    let mut env = ProbeEnv::default();
    env.executables.insert("air".into(), "/usr/bin/air".into());
    env.command_probes.insert(
        "air --help".into(),
        CommandProbeResult {
            exit_code: 0,
            stdout: "An R language formatter".into(),
        },
    );
    let custom = BTreeMap::from([(
        "air".to_string(),
        FormatterConfigEntry {
            environment: Some(BTreeMap::from([("R_ENV".into(), "test".into())])),
            ..FormatterConfigEntry::default()
        },
    )]);
    let Ok(matched) = match_formatters("/proj/analysis.R", &env, &[FormatterConfigLayer::Entries(custom)]) else {
        panic!("expected matched R formatter");
    };
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].name, "air");
    assert_eq!(
        matched[0].command,
        vec!["/usr/bin/air", "format", "/proj/analysis.R"]
    );
    assert_eq!(
        matched[0].environment,
        Some(BTreeMap::from([("R_ENV".into(), "test".into())]))
    );
}

#[test]
fn activity_calendar_grid_clipping_leap_day_and_timezone_parity() {
    // 2024-02-26T00:00:00Z -> 2024-03-12T00:00:00Z (spans leap day 2024-02-29 & US DST 2024-03-10)
    let leap_input = ActivityCalendarInput {
        from: 1_708_905_600_000.0,
        to: 1_710_201_600_000.0,
        max_weeks: 53.0,
        activity: vec![
            ActivityDay {
                date: "2024-02-29".into(),
                steps: 10.0,
            },
            ActivityDay {
                date: "2024-03-10".into(),
                steps: 40.0,
            },
        ],
    };
    let Ok(cal) = activity_calendar_utc(&leap_input) else {
        panic!("expected valid leap calendar");
    };
    assert!(!cal.clipped);
    assert_eq!(cal.weeks.len(), 3);
    let dates: BTreeSet<&str> = cal.weeks.iter().flatten().map(|c| c.date.as_str()).collect();
    assert_eq!(dates.len(), 21);
    assert!(dates.contains("2024-02-29"));
    assert_eq!(
        cal.months,
        vec![
            ActivityMonth {
                week: 0,
                label: "Feb".into(),
                span: 1,
            },
            ActivityMonth {
                week: 1,
                label: "Mar".into(),
                span: 2,
            },
        ]
    );

    // Fixed timezone offset (+07:00 = +420m) shifts end-exclusive 2026-01-08T00:00Z - 1ms into 2026-01-08 local
    let tz_input = ActivityCalendarInput {
        from: 1_767_225_600_000.0,
        to: 1_767_830_400_000.0,
        max_weeks: 53.0,
        activity: vec![ActivityDay {
            date: "2026-01-01".into(),
            steps: 5.0,
        }],
    };
    let Ok(utc_cal) = activity_calendar_utc(&tz_input) else {
        panic!("expected utc calendar");
    };
    let Ok(bkk_cal) = activity_calendar_with_offset(&tz_input, 420.0) else {
        panic!("expected offset calendar");
    };
    assert_eq!(utc_cal.weeks[1][3].level, -1);
    assert_eq!(bkk_cal.weeks[1][3].level, 0);

    // JSON parity for 53-week cap & negative steps edge case
    let Ok(capped) = activity_calendar_json(json!({
        "from": 1_577_836_800_000_i64,
        "to": 1_767_830_400_000_i64,
        "maxWeeks": 200,
        "activity": [{ "date": "2026-01-01", "steps": 1 }, { "date": "2026-01-02", "steps": 50 }]
    })) else {
        panic!("expected capped json calendar");
    };
    assert_eq!(capped["clipped"], json!(true));
    assert_eq!(capped["weeks"].as_array().map(Vec::len), Some(53));
}

#[test]
fn latex_render_unicode_inline_oracle_vectors_and_svg() {
    // Representative vectors verified against upstream 501-case P.2 oracle
    let Ok(euler) = latex_render::render(r"e^{i\pi} + 1 = 0") else {
        panic!("expected Euler identity");
    };
    assert_eq!(euler.height, 2);
    assert!(euler.to_string().contains("iπ"));
    assert!(euler.to_string().contains("+ 1 = 0"));
    // Check exact baseline/text of Euler identity directly via inline & display
    let Ok(euler_inline) = latex_render::render_latex_inline(r"E = mc^2") else {
        panic!("expected inline E=mc^2");
    };
    assert_eq!(euler_inline, "E = mc²");

    let Ok(frac) = latex_render::render(r"\frac{a+b}{c+d}") else {
        panic!("expected fraction");
    };
    assert_eq!(frac.height, 3);
    assert_eq!(frac.baseline, 1);
    assert_eq!(frac.to_string(), " a + b\n───────\n c + d");

    let Ok(sum) = latex_render::render(r"\sum_{i=1}^{n} i") else {
        panic!("expected summation");
    };
    assert!(sum.height >= 3);
    assert!(sum.to_string().contains('∑') || sum.to_string().contains('╲'));

    // Combining musical symbol width parity (P.2 oracle edge case)
    let Ok(mus) = latex_render::render("\\alpha\u{1d167}^2") else {
        panic!("expected musical combining mark render");
    };
    assert_eq!(mus.width, 2);
    assert_eq!(mus.to_string(), "α\u{1d167}²");

    // Color & styled spans
    let Some(line) = latex_render::inline_line(r"\textcolor{blue}{x} = \textcolor{#ff8800}{42}") else {
        panic!("expected colored inline line");
    };
    assert!(line.iter().any(|s| s.fg == Some(TextColor::Rgba(LatexRgba::rgb(0, 0, 255)))));
    assert!(line.iter().any(|s| s.fg == Some(TextColor::Rgba(LatexRgba::rgb(255, 136, 0)))));

    // Incomplete streaming mode tolerates unclosed group
    let incomplete = LatexMode {
        incomplete: true,
        ..LatexMode::default()
    };
    let Ok(streamed) = latex_render::render_mode(r"\frac{1}{2+", &LatexOptions::default(), incomplete) else {
        panic!("expected incomplete mode render");
    };
    assert!(streamed.height >= 3);

    // Pure-Rust SVG output (display & inline, XML-safe)
    let Ok(svg) = latex_render::render_latex_svg(r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}") else {
        panic!("expected display svg");
    };
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.ends_with("</svg>"));
    assert!(svg.contains("data-latex-mode=\"display\""));

    let Ok(inline_svg) = latex_render::render_latex_svg_with(
        r"a < b \land c > d",
        &LatexSvgOptions {
            display: false,
            ..LatexSvgOptions::default()
        },
    ) else {
        panic!("expected inline svg");
    };
    assert!(inline_svg.contains("&lt;") && inline_svg.contains("&gt;"));
    assert!(inline_svg.contains("data-latex-mode=\"inline\""));
}

#[test]
fn mermaid_layout_all_six_diagram_kinds_unicode_svg_and_streaming() {
    let palette = MermaidPalette::default_dark();
    let cases = [
        (
            MermaidKind::Flowchart,
            "flowchart LR\n  A[Client] --> B{Router}\n  B -->|ok| C[(Database)]",
            "Database",
        ),
        (
            MermaidKind::Sequence,
            "sequenceDiagram\n  participant A as Alice\n  participant B as Bob\n  A->>B: Ping\n  B-->>A: Pong",
            "Pong",
        ),
        (
            MermaidKind::State,
            "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Active: run\n  Active --> [*]",
            "Active",
        ),
        (
            MermaidKind::Timeline,
            "timeline\n  title Release\n  2026 : Alpha : Beta",
            "Alpha",
        ),
        (
            MermaidKind::GitGraph,
            "gitGraph\n  commit id: \"c1\"\n  branch dev\n  checkout dev\n  commit id: \"c2\"\n  checkout main\n  merge dev",
            "dev",
        ),
        (
            MermaidKind::Gantt,
            "gantt\n  title Schedule\n  dateFormat YYYY-MM-DD\n  section Core\n  Port :p1, 2026-01-01, 5d",
            "Port",
        ),
    ];

    for (expected_kind, src, needle) in cases {
        assert_eq!(mermaid_layout::detect(src), Some(expected_kind));
        let MermaidRendered::Diagram(diagram) = mermaid_layout::render(src, 100, &palette) else {
            panic!("expected diagram for {:?}", expected_kind);
        };
        assert_eq!(diagram.kind, expected_kind);
        assert!(diagram.height() > 0);

        let Ok(unicode) = mermaid_layout::render_mermaid_unicode(src, 100) else {
            panic!("expected unicode output for {:?}", expected_kind);
        };
        assert!(
            unicode.contains(needle),
            "missing {needle} in {:?} unicode:\n{unicode}",
            expected_kind
        );

        let Ok(svg) = mermaid_layout::render_mermaid_svg_with(
            src,
            100,
            &MermaidPalette::default_light(),
            &MermaidSvgOptions::default(),
        ) else {
            panic!("expected svg output for {:?}", expected_kind);
        };
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains(needle));
    }

    // Streaming partial tail fallback (renders valid prefix before unsupported trailing line)
    let streaming_tail = "flowchart LR\n  A[Start] --> B[End]\n  C((cir";
    let MermaidRendered::Syntax {
        kind: MermaidKind::Flowchart,
        prefix: Some(prefix_diagram),
    } = mermaid_layout::render(streaming_tail, 100, &palette)
    else {
        panic!("expected streaming prefix fallback diagram");
    };
    let prefix_text = mermaid_layout::diagram_to_unicode(&prefix_diagram);
    assert!(prefix_text.contains("Start") && prefix_text.contains("End"));

    // Non-mermaid text returns Rendered::Code
    assert_eq!(
        mermaid_layout::render("plain text not a diagram", 80, &palette),
        MermaidRendered::Code
    );
}
