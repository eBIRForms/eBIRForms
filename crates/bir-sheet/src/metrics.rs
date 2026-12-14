//! Font metrics and CSS-like text measurement ported from the HTML print oracle.

pub(crate) const UNITS_PER_EM: f64 = 2048.0;
pub(crate) const TAB_SPACES: f64 = 8.0;
pub(crate) const FALLBACK_EMS: f64 = 1.3;

const ARIMO_ADVANCES: &[(u32, u16)] = &[
    (0x0020, 569),
    (0x0021, 569),
    (0x0022, 727),
    (0x0023, 1139),
    (0x0024, 1139),
    (0x0025, 1821),
    (0x0026, 1366),
    (0x0027, 391),
    (0x0028, 682),
    (0x0029, 682),
    (0x002A, 797),
    (0x002B, 1196),
    (0x002C, 569),
    (0x002D, 682),
    (0x002E, 569),
    (0x002F, 569),
    (0x0030, 1139),
    (0x0031, 1139),
    (0x0032, 1139),
    (0x0033, 1139),
    (0x0034, 1139),
    (0x0035, 1139),
    (0x0036, 1139),
    (0x0037, 1139),
    (0x0038, 1139),
    (0x0039, 1139),
    (0x003A, 569),
    (0x003B, 569),
    (0x003C, 1196),
    (0x003D, 1196),
    (0x003E, 1196),
    (0x003F, 1139),
    (0x0040, 2079),
    (0x0041, 1366),
    (0x0042, 1366),
    (0x0043, 1479),
    (0x0044, 1479),
    (0x0045, 1366),
    (0x0046, 1251),
    (0x0047, 1593),
    (0x0048, 1479),
    (0x0049, 569),
    (0x004A, 1024),
    (0x004B, 1366),
    (0x004C, 1139),
    (0x004D, 1706),
    (0x004E, 1479),
    (0x004F, 1593),
    (0x0050, 1366),
    (0x0051, 1593),
    (0x0052, 1479),
    (0x0053, 1366),
    (0x0054, 1251),
    (0x0055, 1479),
    (0x0056, 1366),
    (0x0057, 1933),
    (0x0058, 1366),
    (0x0059, 1366),
    (0x005A, 1251),
    (0x005B, 569),
    (0x005C, 569),
    (0x005D, 569),
    (0x005E, 961),
    (0x005F, 1139),
    (0x0060, 682),
    (0x0061, 1139),
    (0x0062, 1139),
    (0x0063, 1024),
    (0x0064, 1139),
    (0x0065, 1139),
    (0x0066, 569),
    (0x0067, 1139),
    (0x0068, 1139),
    (0x0069, 455),
    (0x006A, 455),
    (0x006B, 1024),
    (0x006C, 455),
    (0x006D, 1706),
    (0x006E, 1139),
    (0x006F, 1139),
    (0x0070, 1139),
    (0x0071, 1139),
    (0x0072, 682),
    (0x0073, 1024),
    (0x0074, 569),
    (0x0075, 1139),
    (0x0076, 1024),
    (0x0077, 1479),
    (0x0078, 1024),
    (0x0079, 1024),
    (0x007A, 1024),
    (0x007B, 684),
    (0x007C, 532),
    (0x007D, 684),
    (0x007E, 1196),
    (0x00A0, 569),
    (0x00A1, 682),
    (0x00A2, 1139),
    (0x00A3, 1139),
    (0x00A4, 1139),
    (0x00A5, 1139),
    (0x00A6, 532),
    (0x00A7, 1139),
    (0x00A8, 682),
    (0x00A9, 1509),
    (0x00AA, 758),
    (0x00AB, 1139),
    (0x00AC, 1196),
    (0x00AD, 682),
    (0x00AE, 1509),
    (0x00AF, 1131),
    (0x00B0, 819),
    (0x00B1, 1124),
    (0x00B2, 682),
    (0x00B3, 682),
    (0x00B4, 682),
    (0x00B5, 1180),
    (0x00B6, 1100),
    (0x00B7, 682),
    (0x00B8, 682),
    (0x00B9, 682),
    (0x00BA, 748),
    (0x00BB, 1139),
    (0x00BC, 1708),
    (0x00BD, 1708),
    (0x00BE, 1708),
    (0x00BF, 1251),
    (0x00C0, 1366),
    (0x00C1, 1366),
    (0x00C2, 1366),
    (0x00C3, 1366),
    (0x00C4, 1366),
    (0x00C5, 1366),
    (0x00C6, 2048),
    (0x00C7, 1479),
    (0x00C8, 1366),
    (0x00C9, 1366),
    (0x00CA, 1366),
    (0x00CB, 1366),
    (0x00CC, 569),
    (0x00CD, 569),
    (0x00CE, 569),
    (0x00CF, 569),
    (0x00D0, 1479),
    (0x00D1, 1479),
    (0x00D2, 1593),
    (0x00D3, 1593),
    (0x00D4, 1593),
    (0x00D5, 1593),
    (0x00D6, 1593),
    (0x00D7, 1196),
    (0x00D8, 1593),
    (0x00D9, 1479),
    (0x00DA, 1479),
    (0x00DB, 1479),
    (0x00DC, 1479),
    (0x00DD, 1366),
    (0x00DE, 1366),
    (0x00DF, 1251),
    (0x00E0, 1139),
    (0x00E1, 1139),
    (0x00E2, 1139),
    (0x00E3, 1139),
    (0x00E4, 1139),
    (0x00E5, 1139),
    (0x00E6, 1821),
    (0x00E7, 1024),
    (0x00E8, 1139),
    (0x00E9, 1139),
    (0x00EA, 1139),
    (0x00EB, 1139),
    (0x00EC, 569),
    (0x00ED, 569),
    (0x00EE, 569),
    (0x00EF, 569),
    (0x00F0, 1139),
    (0x00F1, 1139),
    (0x00F2, 1139),
    (0x00F3, 1139),
    (0x00F4, 1139),
    (0x00F5, 1139),
    (0x00F6, 1139),
    (0x00F7, 1124),
    (0x00F8, 1251),
    (0x00F9, 1139),
    (0x00FA, 1139),
    (0x00FB, 1139),
    (0x00FC, 1139),
    (0x00FD, 1024),
    (0x00FE, 1139),
    (0x00FF, 1024),
    (0x0131, 569),
    (0x0152, 2048),
    (0x0153, 1933),
    (0x02BB, 455),
    (0x02BC, 455),
    (0x02C6, 683),
    (0x02DA, 682),
    (0x02DC, 682),
    (0x0300, 0),
    (0x0301, 0),
    (0x0303, 0),
    (0x0304, 0),
    (0x0308, 0),
    (0x0309, 0),
    (0x0323, 0),
    (0x0329, 0),
    (0x2002, 1024),
    (0x2009, 410),
    (0x200B, 0),
    (0x2013, 1139),
    (0x2014, 2048),
    (0x2018, 455),
    (0x2019, 455),
    (0x201A, 455),
    (0x201C, 682),
    (0x201D, 682),
    (0x201E, 682),
    (0x2022, 717),
    (0x2026, 2048),
    (0x2032, 384),
    (0x2033, 725),
    (0x2039, 682),
    (0x203A, 682),
    (0x2044, 342),
    (0x20AC, 1139),
    (0x2122, 2048),
    (0x2191, 1024),
    (0x2193, 1024),
    (0x2212, 1196),
    (0x2215, 342),
    (0xFEFF, 0),
    (0xFFFD, 1721),
];

const TINOS_ADVANCES: &[(u32, u16)] = &[
    (0x0020, 512),
    (0x0021, 682),
    (0x0022, 836),
    (0x0023, 1024),
    (0x0024, 1024),
    (0x0025, 1706),
    (0x0026, 1593),
    (0x0027, 369),
    (0x0028, 682),
    (0x0029, 682),
    (0x002A, 1024),
    (0x002B, 1155),
    (0x002C, 512),
    (0x002D, 682),
    (0x002E, 512),
    (0x002F, 569),
    (0x0030, 1024),
    (0x0031, 1024),
    (0x0032, 1024),
    (0x0033, 1024),
    (0x0034, 1024),
    (0x0035, 1024),
    (0x0036, 1024),
    (0x0037, 1024),
    (0x0038, 1024),
    (0x0039, 1024),
    (0x003A, 569),
    (0x003B, 569),
    (0x003C, 1155),
    (0x003D, 1155),
    (0x003E, 1155),
    (0x003F, 909),
    (0x0040, 1886),
    (0x0041, 1479),
    (0x0042, 1366),
    (0x0043, 1366),
    (0x0044, 1479),
    (0x0045, 1251),
    (0x0046, 1139),
    (0x0047, 1479),
    (0x0048, 1479),
    (0x0049, 682),
    (0x004A, 797),
    (0x004B, 1479),
    (0x004C, 1251),
    (0x004D, 1821),
    (0x004E, 1479),
    (0x004F, 1479),
    (0x0050, 1139),
    (0x0051, 1479),
    (0x0052, 1366),
    (0x0053, 1139),
    (0x0054, 1251),
    (0x0055, 1479),
    (0x0056, 1479),
    (0x0057, 1933),
    (0x0058, 1479),
    (0x0059, 1479),
    (0x005A, 1251),
    (0x005B, 682),
    (0x005C, 569),
    (0x005D, 682),
    (0x005E, 961),
    (0x005F, 1024),
    (0x0060, 682),
    (0x0061, 909),
    (0x0062, 1024),
    (0x0063, 909),
    (0x0064, 1024),
    (0x0065, 909),
    (0x0066, 682),
    (0x0067, 1024),
    (0x0068, 1024),
    (0x0069, 569),
    (0x006A, 569),
    (0x006B, 1024),
    (0x006C, 569),
    (0x006D, 1593),
    (0x006E, 1024),
    (0x006F, 1024),
    (0x0070, 1024),
    (0x0071, 1024),
    (0x0072, 682),
    (0x0073, 797),
    (0x0074, 569),
    (0x0075, 1024),
    (0x0076, 1024),
    (0x0077, 1479),
    (0x0078, 1024),
    (0x0079, 1024),
    (0x007A, 909),
    (0x007B, 983),
    (0x007C, 410),
    (0x007D, 983),
    (0x007E, 1108),
    (0x00A0, 512),
    (0x00A1, 682),
    (0x00A2, 1024),
    (0x00A3, 1024),
    (0x00A4, 1024),
    (0x00A5, 1024),
    (0x00A6, 410),
    (0x00A7, 1024),
    (0x00A8, 682),
    (0x00A9, 1556),
    (0x00AA, 565),
    (0x00AB, 1024),
    (0x00AC, 1155),
    (0x00AD, 682),
    (0x00AE, 1556),
    (0x00AF, 1024),
    (0x00B0, 819),
    (0x00B1, 1124),
    (0x00B2, 614),
    (0x00B3, 614),
    (0x00B4, 682),
    (0x00B5, 1180),
    (0x00B6, 928),
    (0x00B7, 682),
    (0x00B8, 682),
    (0x00B9, 614),
    (0x00BA, 635),
    (0x00BB, 1024),
    (0x00BC, 1536),
    (0x00BD, 1536),
    (0x00BE, 1536),
    (0x00BF, 909),
    (0x00C0, 1479),
    (0x00C1, 1479),
    (0x00C2, 1479),
    (0x00C3, 1479),
    (0x00C4, 1479),
    (0x00C5, 1479),
    (0x00C6, 1821),
    (0x00C7, 1366),
    (0x00C8, 1251),
    (0x00C9, 1251),
    (0x00CA, 1251),
    (0x00CB, 1251),
    (0x00CC, 682),
    (0x00CD, 682),
    (0x00CE, 682),
    (0x00CF, 682),
    (0x00D0, 1479),
    (0x00D1, 1479),
    (0x00D2, 1479),
    (0x00D3, 1479),
    (0x00D4, 1479),
    (0x00D5, 1479),
    (0x00D6, 1479),
    (0x00D7, 1155),
    (0x00D8, 1479),
    (0x00D9, 1479),
    (0x00DA, 1479),
    (0x00DB, 1479),
    (0x00DC, 1479),
    (0x00DD, 1479),
    (0x00DE, 1139),
    (0x00DF, 1024),
    (0x00E0, 909),
    (0x00E1, 909),
    (0x00E2, 909),
    (0x00E3, 909),
    (0x00E4, 909),
    (0x00E5, 909),
    (0x00E6, 1366),
    (0x00E7, 909),
    (0x00E8, 909),
    (0x00E9, 909),
    (0x00EA, 909),
    (0x00EB, 909),
    (0x00EC, 569),
    (0x00ED, 569),
    (0x00EE, 569),
    (0x00EF, 569),
    (0x00F0, 1024),
    (0x00F1, 1024),
    (0x00F2, 1024),
    (0x00F3, 1024),
    (0x00F4, 1024),
    (0x00F5, 1024),
    (0x00F6, 1024),
    (0x00F7, 1124),
    (0x00F8, 1024),
    (0x00F9, 1024),
    (0x00FA, 1024),
    (0x00FB, 1024),
    (0x00FC, 1024),
    (0x00FD, 1024),
    (0x00FE, 1024),
    (0x00FF, 1024),
    (0x0131, 569),
    (0x0152, 1821),
    (0x0153, 1479),
    (0x02BB, 682),
    (0x02BC, 682),
    (0x02C6, 682),
    (0x02DA, 682),
    (0x02DC, 682),
    (0x0300, 0),
    (0x0301, 0),
    (0x0303, 0),
    (0x0304, 0),
    (0x0308, 0),
    (0x0309, 0),
    (0x0323, 0),
    (0x0329, 0),
    (0x2002, 1024),
    (0x2009, 410),
    (0x200B, 0),
    (0x2013, 1024),
    (0x2014, 2048),
    (0x2018, 682),
    (0x2019, 682),
    (0x201A, 682),
    (0x201C, 909),
    (0x201D, 909),
    (0x201E, 909),
    (0x2022, 717),
    (0x2026, 2048),
    (0x2032, 448),
    (0x2033, 853),
    (0x2039, 682),
    (0x203A, 682),
    (0x2044, 342),
    (0x20AC, 1024),
    (0x2122, 2007),
    (0x2191, 1024),
    (0x2193, 1024),
    (0x2212, 1155),
    (0x2215, 342),
    (0xFEFF, 1638),
    (0xFFFD, 1721),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Face {
    Arimo,
    Tinos,
}

impl Face {
    pub(crate) fn of_name(name: &str) -> Self {
        if name.to_ascii_lowercase().contains("tinos") {
            Self::Tinos
        } else {
            Self::Arimo
        }
    }

    fn advances(self) -> &'static [(u32, u16)] {
        match self {
            Self::Arimo => ARIMO_ADVANCES,
            Self::Tinos => TINOS_ADVANCES,
        }
    }

    pub(crate) fn ems(self, text: &str) -> f64 {
        text.chars().map(|c| self.char_ems(c)).sum()
    }

    pub(crate) fn char_ems(self, c: char) -> f64 {
        if c == '\t' {
            return TAB_SPACES * self.char_ems(' ');
        }
        let table = self.advances();
        table
            .binary_search_by_key(&u32::from(c), |(cp, _)| *cp)
            .map_or(FALLBACK_EMS, |at| f64::from(table[at].1) / UNITS_PER_EM)
    }

    fn covers(self, c: char) -> bool {
        if c == '\t' {
            return true;
        }
        self.advances()
            .binary_search_by_key(&u32::from(c), |(cp, _)| *cp)
            .is_ok()
    }
}

/// Whether `text` needs a fallback font beyond the nominal embedded face.
pub(crate) fn needs_font_fallback(face: &str, text: &str) -> bool {
    let face = Face::of_name(face);
    text.chars().any(|c| !face.covers(c))
}

pub(crate) fn is_word_space(c: char) -> bool {
    c == ' ' || c == '\u{a0}'
}

pub(crate) fn is_breakable_whitespace(c: char) -> bool {
    c.is_whitespace() && c != '\u{a0}'
}

pub(crate) fn trim_wrap_start(text: &str) -> &str {
    text.trim_start_matches(is_breakable_whitespace)
}

pub(crate) fn trim_wrap_end(text: &str) -> &str {
    text.trim_end_matches(is_breakable_whitespace)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TextMeasure {
    pub(crate) face: Face,
    pub(crate) word_spacing_pt: f64,
    pub(crate) letter_spacing_pt: f64,
}

impl TextMeasure {
    pub(crate) fn width(&self, text: &str, size: f64) -> f64 {
        if text.contains('\t') {
            return self.width_with_tabs(text, size);
        }
        let spaces = text.chars().filter(|c| is_word_space(*c)).count() as f64;
        let chars = text.chars().count() as f64;
        self.face.ems(text) * size + spaces * self.word_spacing_pt + chars * self.letter_spacing_pt
    }

    fn width_with_tabs(&self, text: &str, size: f64) -> f64 {
        let word = self.word_spacing_pt;
        let letter = self.letter_spacing_pt;
        let space = self.face.char_ems(' ') * size;
        let stop = TAB_SPACES * (space + word + letter);
        text.chars().fold(0.0, |at, c| {
            if c == '\t' {
                if stop <= 0.0 {
                    return at;
                }
                let mut advance = stop - at.rem_euclid(stop);
                if advance < space / 2.0 {
                    advance += stop;
                }
                at + advance
            } else if is_word_space(c) {
                at + self.face.char_ems(c) * size + word + letter
            } else {
                at + self.face.char_ems(c) * size + letter
            }
        })
    }

    pub(crate) fn fit(&self, room: f64, text: &str, max: f64) -> f64 {
        if text.contains('\t') {
            let top = ((max * 100.0).floor() as i64).max(1);
            let size = (1..=top)
                .rev()
                .find(|hundredths| self.width(text, *hundredths as f64 / 100.0) <= room)
                .unwrap_or(1);
            return size as f64 / 100.0;
        }
        let per_pt = self.face.ems(text);
        let size = if per_pt <= 0.0 {
            max
        } else {
            ((room
                - text.chars().count() as f64 * self.letter_spacing_pt
                - text.chars().filter(|c| is_word_space(*c)).count() as f64 * self.word_spacing_pt)
                / per_pt)
                .min(max)
        };
        floor_size(size)
    }
}

pub(crate) fn floor_size(size: f64) -> f64 {
    ((size * 100.0).floor() / 100.0).max(0.01)
}
