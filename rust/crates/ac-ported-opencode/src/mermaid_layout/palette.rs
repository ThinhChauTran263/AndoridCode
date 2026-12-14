//! Color primitives and diagram palettes (replacing `opencode-plugin-abi::Rgba`).

use super::core::color::{blend, with_alpha};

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

    /// Formats as CSS `rgb(r,g,b)` or `rgba(r,g,b,a)` for SVG attributes.
    pub fn to_css(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            let alpha = f64::from(self.a) / 255.0;
            format!("rgba({},{},{},{alpha:.3})", self.r, self.g, self.b)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub text: Rgba,
    pub primary: Rgba,
    pub secondary: Rgba,
    pub muted: Rgba,
    pub warning: Rgba,
    pub background: Rgba,
    pub request: Rgba,
    pub response: Rgba,
    pub note: Rgba,
    pub note_background: Rgba,
    pub box_text: Rgba,
    pub box_border: Rgba,
    pub line: Rgba,
    pub label_background: Rgba,
    pub group: Rgba,
    pub group_text: Rgba,
    pub marker: Rgba,
    pub note_border: Rgba,
    pub note_text: Rgba,
    pub note_connector: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaletteInput {
    pub text: Rgba,
    pub subdued: Rgba,
    pub info: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub background: Rgba,
    pub accent_soft: Rgba,
    pub accent_clear: Rgba,
}

impl Palette {
    /// `createOpenCodeDiagramPalette`.
    pub fn new(input: &PaletteInput) -> Self {
        let secondary = blend(input.text, input.subdued, 0.5);
        let muted = blend(input.text, input.subdued, 0.7);
        Self {
            text: input.text,
            primary: input.text,
            secondary,
            muted,
            warning: input.info,
            background: input.background,
            request: input.success,
            response: input.warning,
            note: input.text,
            note_background: blend(input.background, input.subdued, 0.25),
            box_text: input.text,
            box_border: muted,
            line: input.subdued,
            label_background: with_alpha(input.text, 0.08),
            group: input.accent_soft,
            group_text: input.accent_soft,
            marker: secondary,
            note_border: input.accent_soft,
            note_text: input.accent_clear,
            note_connector: input.accent_soft,
        }
    }

    /// OpenCode default dark theme diagram palette.
    pub fn default_dark() -> Self {
        Self::new(&PaletteInput {
            text: Rgba::rgb(0xff, 0xff, 0xff),
            subdued: Rgba::rgb(0x80, 0x80, 0x80),
            info: Rgba::rgb(0x76, 0x99, 0xfe),
            success: Rgba::rgb(0x9e, 0xe7, 0x7a),
            warning: Rgba::rgb(0xf5, 0xa7, 0x42),
            background: Rgba::rgb(0x08, 0x08, 0x08),
            accent_soft: Rgba::rgb(0x80, 0x77, 0x70),
            accent_clear: Rgba::rgb(0xb0, 0x9c, 0x8d),
        })
    }

    /// OpenCode default light theme diagram palette.
    pub fn default_light() -> Self {
        Self::new(&PaletteInput {
            text: Rgba::rgb(0x10, 0x10, 0x10),
            subdued: Rgba::rgb(0x80, 0x80, 0x80),
            info: Rgba::rgb(0x6c, 0x8f, 0xfe),
            success: Rgba::rgb(0x2d, 0x9a, 0x57),
            warning: Rgba::rgb(0xd6, 0x8c, 0x27),
            background: Rgba::rgb(0xff, 0xff, 0xff),
            accent_soft: Rgba::rgb(0x7d, 0x76, 0x70),
            accent_clear: Rgba::rgb(0x2e, 0x24, 0x1b),
        })
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::default_dark()
    }
}
