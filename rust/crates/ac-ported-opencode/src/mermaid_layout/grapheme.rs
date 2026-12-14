//! Pure-Rust extended grapheme cluster iterator (UAX #29 subset covering ASCII,
//! CRLF, combining marks, variation selectors, skin-tone modifiers, ZWJ emoji
//! sequences, keycap combining enclosures, regional indicator flag pairs, and Hangul).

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
        0x0000..=0x0009 | 0x000B..=0x000C | 0x000E..=0x001F | 0x007F..=0x009F | 0x00AD
        | 0x061C | 0x200B | 0x200E..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFEFF
        | 0xFFF9..=0xFFFB => Kind::Control,
        // Combining diacritical marks, variation selectors, skin tones, tag characters, keycap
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

impl<'a> Graphemes<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, offset: 0 }
    }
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
                (Kind::HangulL, Kind::HangulL | Kind::HangulV | Kind::HangulLV | Kind::HangulLVT) => {
                    true
                }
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
    Graphemes::new(text)
}
