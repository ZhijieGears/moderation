//! A text as people read it: without the ways to write the same letter differently.

use std::ops::Range;

use unicode_normalization::char::decompose_compatible;

use crate::error::Error;

/// How long a text may be, in bytes.
pub(crate) const MOST: usize = 1024 * 1024;

/// One sign that can be seen, in its plainest form, and where it stands in the text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
    pub(crate) c: char,
    pub(crate) from: u32,
    pub(crate) to: u32,
}

impl Glyph {
    pub(crate) fn at(&self) -> Range<usize> {
        self.from as usize..self.to as usize
    }
}

/// What to do with letters of one script that look like letters of another, such as the Cyrillic `а`.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Twins {
    /// Leave them.
    Keep,
    /// Write all of them in Latin letters.
    Latin,
    /// Write them in Latin letters unless they are at home: a Russian text is full of them.
    Judge,
}

/// Lower case, no accents, one form for each letter, only what can be seen.
pub(crate) fn fold(text: &str, twins: Twins) -> Result<Vec<Glyph>, Error> {
    if text.len() > MOST {
        return Err(Error::TooMuch("text"));
    }
    let mut out = Folded {
        glyphs: Vec::with_capacity(text.len()),
        twins: Vec::new(),
        own: [0; SCRIPTS],
        alike: [0; SCRIPTS],
    };
    for (from, c) in text.char_indices() {
        let place = (from as u32, (from + c.len_utf8()) as u32);
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase(), place);
        } else if let Some(simple) = han(c) {
            out.push(simple, place);
        } else if unseen(c) {
            // It belongs to what stands before it.
            if let Some(last) = out.glyphs.last_mut().filter(|g| g.to == place.0) {
                last.to = place.1;
            }
        } else if let Some(plain) = enclosed(c) {
            out.push(plain, place);
        } else if matches!(c, '\u{AC00}'..='\u{D7A3}') {
            out.push(c, place);
        } else {
            decompose_compatible(c, |c| out.letter(c, place));
        }
    }
    out.judge(twins);
    Ok(out.glyphs)
}

const SCRIPTS: usize = 4;

struct Folded {
    glyphs: Vec<Glyph>,
    /// Which glyphs look like a Latin letter: number, script, that letter.
    twins: Vec<(usize, usize, char)>,
    /// How many letters of a script look like no Latin letter.
    own: [usize; SCRIPTS],
    /// How many do.
    alike: [usize; SCRIPTS],
}

impl Folded {
    fn push(&mut self, c: char, (from, to): (u32, u32)) {
        self.glyphs.push(Glyph { c, from, to });
    }

    fn letter(&mut self, c: char, place: (u32, u32)) {
        if c.is_ascii() {
            return self.push(c.to_ascii_lowercase(), place);
        }
        if unseen(c) || self.syllable(c, place) {
            return;
        }
        if let Some(digit) = digit(c) {
            return self.push(digit, place);
        }
        if let Some(plain) = latin(c) {
            for c in plain.chars() {
                self.push(c, place);
            }
            return;
        }
        if let Some(script) = script(c) {
            match twin(c) {
                Some(latin) => {
                    self.twins.push((self.glyphs.len(), script, latin));
                    self.bump(script, true);
                }
                None => self.bump(script, false),
            }
        }
        match han(c) {
            Some(simple) => self.push(simple, place),
            // One letter for one: İ is dealt with by its accent, ς has two small forms.
            None => {
                let low = c.to_lowercase().next().unwrap_or(c);
                self.push(if low == 'ς' { 'σ' } else { low }, place);
            }
        }
    }

    fn bump(&mut self, script: usize, alike: bool) {
        let counts = if alike {
            &mut self.alike
        } else {
            &mut self.own
        };
        if let Some(count) = counts.get_mut(script) {
            *count += 1;
        }
    }

    /// Korean letters put together to a syllable, as they are usually written.
    fn syllable(&mut self, c: char, (from, to): (u32, u32)) -> bool {
        let Some(last) = self.glyphs.last_mut().filter(|g| g.to >= from) else {
            return false;
        };
        let (before, c) = (last.c as u32, c as u32);
        let whole = match (before, c) {
            (0x1100..=0x1112, 0x1161..=0x1175) => {
                0xAC00 + ((before - 0x1100) * 21 + c - 0x1161) * 28
            }
            (0xAC00..=0xD7A3, 0x11A8..=0x11C2) if (before - 0xAC00).is_multiple_of(28) => {
                before + c - 0x11A7
            }
            _ => return false,
        };
        last.c = char::from_u32(whole).unwrap_or(last.c);
        last.to = to;
        true
    }

    /// Writes letters that look like Latin ones in Latin letters, where they are not at home.
    fn judge(&mut self, twins: Twins) {
        if twins == Twins::Keep {
            return;
        }
        // In Russian about two letters of five look like no Latin one.
        let home: Vec<bool> = (self.own.iter().zip(self.alike))
            .map(|(own, alike)| twins == Twins::Judge && own * 4 >= alike && *own > 0)
            .collect();
        let found = std::mem::take(&mut self.twins);
        // In a word that is Latin in part they are not at home either.
        let mut mixed: Range<usize> = 0..0;
        let mut is_mixed = false;
        for (i, script, latin) in found {
            if home.get(script) == Some(&true) {
                if !mixed.contains(&i) {
                    mixed = self.word(i);
                    let word = self.glyphs.get(mixed.clone()).unwrap_or_default();
                    is_mixed = word.iter().any(|g| g.c.is_ascii_lowercase());
                }
                if !is_mixed {
                    continue;
                }
            }
            if let Some(glyph) = self.glyphs.get_mut(i) {
                glyph.c = latin;
            }
        }
    }

    /// From where to where the word goes in which this glyph stands.
    fn word(&self, i: usize) -> Range<usize> {
        let letter = |g: &&Glyph| g.c.is_alphabetic() && !wide(g.c);
        let (before, after) = self.glyphs.split_at(i);
        let start = i - before.iter().rev().take_while(letter).count();
        start..i + after.iter().take_while(letter).count().max(1)
    }
}

/// Whether nobody sees it, or it only sits on another letter.
fn unseen(c: char) -> bool {
    matches!(c,
        '\u{AD}' | '\u{34F}' | '\u{640}' | '\u{670}' | '\u{61C}'
        | '\u{300}'..='\u{36F}' | '\u{483}'..='\u{489}'
        | '\u{591}'..='\u{5BD}' | '\u{5BF}' | '\u{5C1}'..='\u{5C2}' | '\u{5C4}'..='\u{5C5}' | '\u{5C7}'
        | '\u{610}'..='\u{61A}' | '\u{64B}'..='\u{65F}' | '\u{6D6}'..='\u{6DC}' | '\u{6DF}'..='\u{6E8}'
        | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}' | '\u{180B}'..='\u{180F}'
        | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}'
        | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}'
        | '\u{20D0}'..='\u{20FF}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}'
        | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}' | '\u{1BCA0}'..='\u{1BCA3}'
        | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}')
}

/// Letters and digits in black circles and squares, which Unicode does not take apart.
fn enclosed(c: char) -> Option<char> {
    let (first, plain) = match c {
        '\u{1F150}'..='\u{1F169}' => (0x1F150, 'a'),
        '\u{1F170}'..='\u{1F189}' => (0x1F170, 'a'),
        '\u{2776}'..='\u{277E}' => (0x2776, '1'),
        '\u{2780}'..='\u{2788}' => (0x2780, '1'),
        '\u{278A}'..='\u{2792}' => (0x278A, '1'),
        '\u{24F5}'..='\u{24FD}' => (0x24F5, '1'),
        '\u{24FF}' => (0x24FF, '0'),
        _ => return None,
    };
    char::from_u32(c as u32 - first + plain as u32)
}

/// The digits of other scripts.
fn digit(c: char) -> Option<char> {
    /// Where the ten digits of a script begin.
    const ZEROS: [u32; 24] = [
        0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6,
        0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1B50, 0xABF0,
    ];
    let zero = ZEROS.iter().rfind(|zero| **zero <= c as u32)?;
    char::from_digit(c as u32 - zero, 10)
}

/// Latin letters that Unicode does not take apart.
fn latin(c: char) -> Option<&'static str> {
    Some(match c {
        'ß' | 'ẞ' => "ss",
        'æ' | 'Æ' => "ae",
        'œ' | 'Œ' => "oe",
        'ø' | 'Ø' | 'ᴏ' => "o",
        'đ' | 'Đ' | 'ð' | 'Ð' | 'ᴅ' => "d",
        'ħ' | 'Ħ' | 'ʜ' => "h",
        'ı' | 'ɪ' | 'ɩ' => "i",
        'ł' | 'Ł' | 'ʟ' => "l",
        'ŧ' | 'Ŧ' | 'ᴛ' => "t",
        'ɑ' | 'ᴀ' => "a",
        'ʙ' => "b",
        'ᴄ' => "c",
        'ᴇ' => "e",
        'ƒ' | 'ꜰ' => "f",
        'ɡ' | 'ɢ' => "g",
        'ȷ' | 'ᴊ' => "j",
        'ᴋ' => "k",
        'ᴍ' => "m",
        'ɴ' => "n",
        'ᴘ' => "p",
        'ʀ' => "r",
        'ꜱ' => "s",
        'ᴜ' | 'ʋ' => "u",
        'ᴠ' => "v",
        'ᴡ' => "w",
        'ʏ' => "y",
        'ᴢ' => "z",
        _ => return None,
    })
}

/// Which of the scripts that have twins of Latin letters it belongs to.
fn script(c: char) -> Option<usize> {
    if !c.is_alphabetic() {
        return None;
    }
    match c as u32 {
        0x370..=0x3FF => Some(0),
        0x400..=0x52F => Some(1),
        0x531..=0x586 => Some(2),
        0x13A0..=0x13FD | 0xAB70..=0xABBF => Some(3),
        _ => None,
    }
}

/// The Latin letter it looks like, by the list of Unicode (confusables.txt).
fn twin(c: char) -> Option<char> {
    Some(match c {
        'а' | 'А' | 'α' | 'Α' | 'Ꭺ' => 'a',
        'Ь' | 'ь' | 'В' | 'в' | 'β' | 'Β' | 'Ᏼ' | 'Ꮟ' => 'b',
        'с' | 'С' | 'ϲ' | 'Ϲ' | 'Ꮯ' | 'ꮯ' => 'c',
        'ԁ' | 'Ꭰ' | 'Ꮷ' => 'd',
        'е' | 'Е' | 'ҽ' | 'ε' | 'Ε' | 'Ꭼ' => 'e',
        'ք' | 'Ϝ' => 'f',
        'Ԍ' | 'ց' | 'Ꮐ' | 'Ᏻ' => 'g',
        'һ' | 'Һ' | 'Н' | 'н' | 'Η' | 'հ' | 'Ꮒ' | 'Ꮋ' => 'h',
        'і' | 'І' | 'Ӏ' | 'ӏ' | 'ι' | 'Ι' | 'Ꭵ' | 'ꭵ' | 'ւ' => 'i',
        'ј' | 'Ј' | 'ϳ' | 'Ϳ' | 'յ' | 'Ꭻ' => 'j',
        'К' | 'к' | 'κ' | 'Κ' | 'Ꮶ' => 'k',
        'Ꮮ' => 'l',
        'М' | 'м' | 'Μ' | 'Ꮇ' => 'm',
        'η' | 'Ν' | 'ո' | 'ռ' => 'n',
        'о' | 'О' | 'ο' | 'Ο' | 'σ' | 'օ' | 'Օ' => 'o',
        'р' | 'Р' | 'ρ' | 'Ρ' | 'Ꮲ' => 'p',
        'ԛ' | 'Ԛ' | 'գ' | 'զ' => 'q',
        'г' | 'Ꭱ' | 'Ꮢ' | 'ꮁ' => 'r',
        'ѕ' | 'Ѕ' | 'Տ' | 'Ꮥ' | 'Ꮪ' | 'ꮪ' => 's',
        'Т' | 'т' | 'τ' | 'Τ' | 'Ꭲ' => 't',
        'μ' | 'υ' | 'ս' | 'Ս' => 'u',
        'ѵ' | 'Ѵ' | 'ν' | 'Ꮩ' | 'ꮩ' => 'v',
        'ѡ' | 'ш' | 'ԝ' | 'Ԝ' | 'ω' | 'ա' | 'Ꮃ' | 'Ꮤ' | 'ꮃ' => 'w',
        'х' | 'Х' | 'χ' | 'Χ' => 'x',
        'у' | 'У' | 'ү' | 'Ү' | 'γ' | 'Υ' | 'Ꭹ' | 'Ꮍ' => 'y',
        'Ζ' | 'ζ' | 'Ꮓ' | 'ꮓ' => 'z',
        _ => return None,
    })
}

/// Whether it is of a script in which spaces do not tell where a word begins and ends: they are not written, or, as in Korean, endings follow without one.
pub(crate) fn wide(c: char) -> bool {
    matches!(c as u32,
        0xE00..=0xEFF | 0x1000..=0x109F | 0x1780..=0x17FF
        | 0x3005..=0x3007 | 0x3041..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

/// Whether it is part of a word: a letter, a digit, or a sign that a letter needs.
pub(crate) fn letter(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || (!c.is_ascii()
            && (c.is_alphanumeric()
                || matches!(c, '\u{3099}' | '\u{309A}' | '\u{E47}'..='\u{E4E}' | '\u{EC8}'..='\u{ECE}'
                    | '\u{1037}' | '\u{1039}' | '\u{103A}' | '\u{17C6}'..='\u{17D3}')
                // The signs of the scripts of India.
                || matches!(c as u32, 0x900..=0xDFF)
                    && !matches!(c, '\u{964}' | '\u{965}' | '\u{970}' | '\u{DF4}')))
}

const HAN: u32 = 0x4E00;
const HANS: usize = 0x5200;

/// The simplified form of every usual Chinese character. Made while compiling.
static SIMPLE: [u16; HANS] = simple();

#[allow(clippy::indexing_slicing, reason = "it runs while compiling")]
const fn simple() -> [u16; HANS] {
    /// A traditional character, its simplified form, the next traditional one, and so on: from OpenCC, `TSCharacters.txt`, Apache-2.0.
    const PAIRS: &[u8] = include_bytes!("han.txt");
    let mut out = [0; HANS];
    let mut i = 0;
    while i < HANS {
        out[i] = HAN as u16 + i as u16;
        i += 1;
    }
    let mut i = 0;
    while i < PAIRS.len() {
        out[(three(PAIRS, i) - HAN as u16) as usize] = three(PAIRS, i + 3);
        i += 6;
    }
    out
}

/// A character of three bytes in UTF-8, as they all are.
#[allow(clippy::indexing_slicing, reason = "it runs while compiling")]
const fn three(bytes: &[u8], i: usize) -> u16 {
    ((bytes[i] as u16 & 15) << 12) | ((bytes[i + 1] as u16 & 63) << 6) | (bytes[i + 2] as u16 & 63)
}

/// The simplified form of a usual Chinese character; nothing for everything else.
fn han(c: char) -> Option<char> {
    let i = (c as u32).checked_sub(HAN)?;
    let simple = SIMPLE.get(i as usize)?;
    char::from_u32(u32::from(*simple))
}
