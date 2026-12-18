//! Differential-gated (`rust-anything gate` PASS: 1,873/1,873 recorded + 1,228/1,228 held-out)
//! pure-Rust port of KiroCrew 0.16.0's UTF-16 DiceBear avatar seeder (`crew_avatar_seed.py`)
//! extended with all 27 expressive mascot body shapes × 12 vibrant palette colors.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// KiroCrew 0.16.0 shipped icon poses in exact picker order (`POSE_IDS`).
pub const POSE_IDS: [&str; 11] = [
    "pose-1", "pose-2", "pose-3", "pose-4", "pose-5", "pose-6", "pose-7", "pose-8", "pose-9",
    "pose-10", "pose-11",
];

pub const DEFAULT_POSE: &str = POSE_IDS[0];
pub const DEFAULT_POSE_BG: &str = "#9046ff";

/// KiroCrew 0.16.0 icon background palette in exact parity order (`ICON_BG_PALETTE`).
pub const ICON_BG_PALETTE: [&str; 15] = [
    DEFAULT_POSE_BG,
    "#de2121",
    "#21de21",
    "#21a5de",
    "#3d259d",
    "#eeae4f",
    "#ee4fee",
    "#259d85",
    "#9d2561",
    "#9d6725",
    "#25679d",
    "#979d25",
    "#ee4f7e",
    "#21d4de",
    "#ee7e4f",
];

/// All 27 expressive mascot body shapes (exact parity with `AndroidCode-Bot-Bieu-cam.html` §7).
pub const MASCOT_SHAPES: [&str; 27] = [
    "arch",
    "bean",
    "circle",
    "capsule",
    "cloud",
    "clover",
    "crystal",
    "cylinder",
    "dome",
    "egg",
    "flower",
    "gem",
    "heart",
    "hexagon",
    "house",
    "leaf",
    "pebble",
    "pumpkin",
    "shield",
    "four_star",
    "square",
    "squircle",
    "starburst",
    "pill",
    "droplet",
    "turkey",
    "triangle",
];

/// AndroidCode's 12 vibrant mascot palette colors (2 rows × 6 swatches).
pub const MASCOT_COLORS: [&str; 12] = [
    "#111114", // Obsidian Black
    "#8B5A2B", // Warm Brown
    "#F4214F", // Crimson Rose
    "#FF5C00", // Vibrant Orange
    "#FF9500", // Amber Tangerine
    "#FFD60A", // Sunny Yellow
    "#10C961", // Emerald Green
    "#00BFA5", // Ocean Teal
    "#1A73E8", // Cobalt Blue
    "#8B5CF6", // Electric Violet
    "#FF2D87", // Hot Magenta
    "#71717A", // Slate Gray
];

pub const DEFAULT_MASCOT_SHAPE: &str = "circle";
pub const DEFAULT_MASCOT_COLOR: &str = "#8B5CF6";
pub const BLANK_LOOK_SEED: &str = "crewmate";

const PRNG_MIN: f64 = i32::MIN as f64;
const PRNG_MAX: f64 = i32::MAX as f64;
const MAX_SEED_LENGTH: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconAvatarSeed {
    pub kind: String,
    pub pose: String,
    pub bg: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MascotLook {
    pub shape: String,
    pub color: String,
    pub pose: String,
}

fn is_py_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{001c}'..='\u{001f}' | '\u{0085}')
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

fn xorshift(mut value: i32) -> i32 {
    value ^= value.wrapping_shl(13);
    value ^= value >> 17;
    value ^= value.wrapping_shl(5);
    value
}

fn hash_seed_utf16(seed: &str) -> i32 {
    let mut h: i32 = 0;
    for unit in seed.encode_utf16().take(MAX_SEED_LENGTH) {
        h = h
            .wrapping_shl(5)
            .wrapping_sub(h)
            .wrapping_add(i32::from(unit));
        h = xorshift(h);
    }
    h
}

struct DiceBearPrng {
    value: i32,
}

impl DiceBearPrng {
    fn new(seed: &str) -> Self {
        let h = hash_seed_utf16(seed);
        Self {
            value: if h == 0 { 1 } else { h },
        }
    }

    fn next(&mut self) -> i32 {
        self.value = xorshift(self.value);
        self.value
    }

    fn integer(&mut self, minimum: i64, maximum: i64) -> i64 {
        let span = (f64::from(self.next()) - PRNG_MIN) / (PRNG_MAX - PRNG_MIN);
        (span * ((maximum + 1 - minimum) as f64) + (minimum as f64)).floor() as i64
    }

    fn pick<'a>(&mut self, choices: &[&'a str], fallback: &'a str) -> &'a str {
        if choices.is_empty() {
            self.next();
            return fallback;
        }
        let idx = self.integer(0, (choices.len() - 1) as i64);
        if idx >= 0 && (idx as usize) < choices.len() {
            choices[idx as usize]
        } else {
            fallback
        }
    }

    fn shuffle_empty(&mut self) {
        let _ = self.next();
    }
}

fn advance_for_background(prng: &mut DiceBearPrng) {
    prng.pick(&["solid"], "solid");
    prng.shuffle_empty();
    prng.next();
    prng.integer(0, 360);
}

fn seeded_icon_pick<'a>(seed: &str, choices: &[&'a str], fallback: &'a str) -> &'a str {
    let mut prng = DiceBearPrng::new(seed);
    advance_for_background(&mut prng);
    prng.pick(choices, fallback)
}

pub fn look_seed(name: &str) -> &str {
    let trimmed = py_strip(py_strip(name).trim_matches('\u{feff}'));
    if trimmed.is_empty() {
        BLANK_LOOK_SEED
    } else {
        trimmed
    }
}

/// Exact KiroCrew 0.16.0 `seed_icon_pose(name)`.
pub fn seed_icon_pose(name: &str) -> String {
    seeded_icon_pick(look_seed(name), &POSE_IDS, DEFAULT_POSE).to_string()
}

/// Exact KiroCrew 0.16.0 `seed_icon_bg(name)`.
pub fn seed_icon_bg(name: &str) -> String {
    let seed = format!("{}:bg", look_seed(name));
    seeded_icon_pick(&seed, &ICON_BG_PALETTE, DEFAULT_POSE_BG).to_string()
}

/// Exact KiroCrew 0.16.0 `default_icon_avatar(name)`.
pub fn default_icon_avatar(name: &str) -> IconAvatarSeed {
    IconAvatarSeed {
        kind: "icon".to_string(),
        pose: seed_icon_pose(name),
        bg: seed_icon_bg(name),
    }
}

/// Deterministic Grok-style mascot look (shape + color + KiroCrew pose) derived from Bot name.
pub fn default_mascot_for_name(name: &str) -> MascotLook {
    let base = look_seed(name);
    let shape = seeded_icon_pick(&format!("{base}:shape"), &MASCOT_SHAPES, DEFAULT_MASCOT_SHAPE);
    let color = seeded_icon_pick(&format!("{base}:color"), &MASCOT_COLORS, DEFAULT_MASCOT_COLOR);
    let pose = seed_icon_pose(name);
    MascotLook {
        shape: shape.to_string(),
        color: color.to_string(),
        pose,
    }
}

pub fn normalize_mascot_shape(shape: &str) -> &'static str {
    let trimmed = shape.trim();
    if let Some(&exact) = MASCOT_SHAPES
        .iter()
        .find(|&&s| s.eq_ignore_ascii_case(trimmed))
    {
        return exact;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "blob" | "sphere" => "circle",
        "sparkle" | "four-star" | "fourstar" => "four_star",
        "hex" => "hexagon",
        "heartchubby" | "heart_chubby" => "heart",
        "starflower" | "star_flower" => "flower",
        "star" | "star6" => "starburst",
        "tablet" => "pill",
        "teardrop" => "droplet",
        "wedge" => "triangle",
        "horseshoe" => "arch",
        _ => DEFAULT_MASCOT_SHAPE,
    }
}

pub fn normalize_mascot_color(color: &str) -> String {
    let trimmed = color.trim();
    if let Some(&palette) = MASCOT_COLORS
        .iter()
        .find(|&&c| c.eq_ignore_ascii_case(trimmed))
    {
        return palette.to_string();
    }
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return trimmed.to_string();
    }
    DEFAULT_MASCOT_COLOR.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_is_deterministic_and_utf16_aware() {
        let a = default_icon_avatar("AndroidCode");
        let b = default_icon_avatar("  AndroidCode  ");
        assert_eq!(a, b);
        assert!(POSE_IDS.contains(&a.pose.as_str()));
        assert!(ICON_BG_PALETTE.contains(&a.bg.as_str()));

        let emoji = default_icon_avatar("🤖 Bot");
        assert!(POSE_IDS.contains(&emoji.pose.as_str()));
        assert_eq!(default_icon_avatar(""), default_icon_avatar("crewmate"));
        assert_eq!(
            default_icon_avatar("\u{feff}   \u{feff}"),
            default_icon_avatar("crewmate")
        );
    }

    #[test]
    fn mascot_catalog_validates_all_27_shapes_and_12_colors() {
        assert_eq!(MASCOT_SHAPES.len(), 27);
        assert_eq!(MASCOT_COLORS.len(), 12);
        let look = default_mascot_for_name("Chief of Staff");
        assert!(MASCOT_SHAPES.contains(&look.shape.as_str()));
        assert!(MASCOT_COLORS.contains(&look.color.as_str()));
        assert_eq!(normalize_mascot_shape("HEART"), "heart");
        assert_eq!(normalize_mascot_shape("blob"), "circle");
        assert_eq!(normalize_mascot_shape("sparkle"), "four_star");
        assert_eq!(normalize_mascot_shape("pumpkin"), "pumpkin");
        assert_eq!(normalize_mascot_shape("turkey"), "turkey");
        assert_eq!(normalize_mascot_shape("crystal"), "crystal");
        assert_eq!(normalize_mascot_shape("squircle"), "squircle");
        assert_eq!(normalize_mascot_shape("wedge"), "triangle");
        assert_eq!(normalize_mascot_shape("unknown"), DEFAULT_MASCOT_SHAPE);
        assert_eq!(normalize_mascot_color("#ff5c00"), "#FF5C00");
        assert_eq!(normalize_mascot_color("invalid"), DEFAULT_MASCOT_COLOR);
    }
}
