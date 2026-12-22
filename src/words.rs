//! Your own words, found also where somebody hides them.

use std::ops::Range;

use daachorse::CharwiseDoubleArrayAhoCorasick;

use crate::error::Error;
use crate::fold::{Glyph, Twins, fold, letter, wide};
use crate::kind::{Act, Kind};

/// How many words a list may have, those that are harmless included.
const MOST_WORDS: usize = 1_000_000;
/// How many hits one text may have: more come only from lists made for it.
const MOST_HITS: usize = 1_000_000;
/// How many letters a word may have.
const MOST_LETTERS: usize = 100;
/// How many signs may stand between two letters that still belong together.
const MOST_GAP: usize = 3;

/// A word, or several, to be found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// The word as you know it: upper and lower case, accents, full width, simplified and traditional Chinese are all the same. 100 letters at most.
    pub text: String,
    /// What it is about.
    pub kind: Kind,
    /// What to do with a text in which it stands openly.
    pub act: Act,
    /// What to do if it can only be found past gaps, repeated letters and digits for letters (`b a d`, `baaad`, `b4d`). Less sure; `None` does not look for that.
    pub hidden: Option<Act>,
    /// Whether it counts only as a whole word, not as a part of a longer one. Says nothing for Chinese, Japanese, Korean, Thai and others that do not put spaces between words: name longer words in which it is harmless.
    pub whole: bool,
}

impl Word {
    /// A whole word; hidden it is for a person to look at.
    pub fn new(text: impl Into<String>, kind: Kind, act: Act) -> Self {
        Self {
            text: text.into(),
            kind,
            act,
            hidden: Some(act.min(Act::Review)),
            whole: true,
        }
    }
}

/// A list of words, ready to be looked for.
#[derive(Clone)]
pub struct Words {
    words: Vec<Word>,
    forms: Vec<Form>,
    /// The letters of all forms, one after the other.
    cells: Vec<Cell>,
    /// The forms in the order of `keys`.
    order: Vec<u32>,
    /// For each key where its forms stand in `order`.
    keys: Vec<Range<u32>>,
    finder: Option<CharwiseDoubleArrayAhoCorasick<u32>>,
}

impl std::fmt::Debug for Words {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Words({})", self.words.len())
    }
}

/// A word in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit<'w> {
    /// Where it stands: bytes of the text you gave.
    pub at: Range<usize>,
    /// Which word it is.
    pub word: &'w Word,
    /// Whether somebody hid it past gaps, repeated letters or digits for letters.
    pub hidden: bool,
    /// What to do, by the word.
    pub act: Act,
}

/// One way in which a word is looked for.
#[derive(Clone)]
struct Form {
    /// Which word; none if it is one of the harmless ones.
    word: Option<u32>,
    cells: Range<u32>,
}

/// A letter, with those that follow and are the same.
#[derive(Clone, Copy, Debug)]
struct Cell {
    c: char,
    run: u16,
    gap: Gap,
    /// The last sign in that gap.
    sign: char,
    from: u32,
    to: u32,
}

/// What stands before a letter.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
enum Gap {
    /// Nothing: it goes on.
    #[default]
    None,
    /// An apostrophe within a word.
    Apostrophe,
    /// Spaces, signs, pictures.
    Soft,
    /// The end of a line.
    Line,
    /// The end of a sentence or a part of it.
    End,
    /// Too much.
    Far,
}

impl Words {
    /// Makes the list ready. `harmless` are longer words, or several, in which one of the words does no harm: `Scunthorpe`, `大便利店`.
    ///
    /// Keep it: making it takes an eighth of a second for 100,000 words.
    pub fn new<W, H>(words: W, harmless: H) -> Result<Self, Error>
    where
        W: IntoIterator<Item = Word>,
        H: IntoIterator,
        H::Item: AsRef<str>,
    {
        let words: Vec<Word> = words.into_iter().take(MOST_WORDS + 1).collect();
        let mut out = Self {
            words: Vec::new(),
            forms: Vec::new(),
            cells: Vec::new(),
            order: Vec::new(),
            keys: Vec::new(),
            finder: None,
        };
        let mut keys: Vec<(String, u32)> = Vec::new();
        for (i, word) in words.iter().enumerate() {
            out.add(&word.text, Some(i as u32), "word", &mut keys)?;
        }
        for (i, text) in harmless.into_iter().enumerate() {
            if words.len() + i >= MOST_WORDS {
                return Err(Error::TooMuch("words"));
            }
            out.add(text.as_ref(), None, "harmless", &mut keys)?;
        }
        if words.len() > MOST_WORDS {
            return Err(Error::TooMuch("words"));
        }
        out.words = words;
        out.index(keys)?;
        Ok(out)
    }

    /// Takes up a word: as it is, and with those letters in Latin that look like Latin ones.
    fn add(
        &mut self,
        text: &str,
        word: Option<u32>,
        name: &'static str,
        keys: &mut Vec<(String, u32)>,
    ) -> Result<(), Error> {
        // Even one with an accent on every letter.
        if text.len() > MOST_LETTERS * 16 {
            return Err(Error::BadField(name));
        }
        let plain = cells(&fold(text, Twins::Keep)?);
        let latin = cells(&fold(text, Twins::Latin)?);
        let letters: usize = plain.iter().map(|c| usize::from(c.run)).sum();
        if letters == 0 || letters > MOST_LETTERS {
            return Err(Error::BadField(name));
        }
        let same = plain.iter().map(|c| c.c).eq(latin.iter().map(|c| c.c));
        for cells in [Some(plain), Some(latin).filter(|_| !same)] {
            let Some(cells) = cells else { continue };
            keys.push((
                cells.iter().map(Cell::key).collect(),
                self.forms.len() as u32,
            ));
            let from = self.cells.len() as u32;
            self.cells.extend(cells);
            self.forms.push(Form {
                word,
                cells: from..self.cells.len() as u32,
            });
        }
        Ok(())
    }

    /// Makes the finder: one entry for all forms with the same key.
    fn index(&mut self, mut keys: Vec<(String, u32)>) -> Result<(), Error> {
        keys.sort_unstable();
        let mut each: Vec<(&str, u32)> = Vec::new();
        for (key, form) in &keys {
            let here = self.order.len() as u32;
            self.order.push(*form);
            match self
                .keys
                .last_mut()
                .filter(|_| each.last().is_some_and(|e| e.0 == key))
            {
                Some(range) => range.end = here + 1,
                None => {
                    each.push((key, self.keys.len() as u32));
                    self.keys.push(here..here + 1);
                }
            }
        }
        if !each.is_empty() {
            let finder = CharwiseDoubleArrayAhoCorasick::with_values(each);
            self.finder = Some(finder.map_err(|_| Error::TooMuch("words"))?);
        }
        Ok(())
    }

    /// All words of the list in a text of 1 MiB at most, in the order in which they stand there.
    pub fn find(&self, text: &str) -> Result<Vec<Hit<'_>>, Error> {
        let cells = cells(&fold(text, Twins::Judge)?);
        let mut hits = Vec::new();
        self.scan(&cells, false, &mut hits)?;
        for spelled in spelled(&cells) {
            self.scan(&spelled, true, &mut hits)?;
        }
        hits.sort_by_key(|h| (h.at.start, h.at.end, std::ptr::from_ref(h.word)));
        hits.dedup_by(|a, b| a.at == b.at && std::ptr::eq(a.word, b.word));
        Ok(hits)
    }

    /// The text with `with` for every letter of the words found, as long as before.
    pub fn mask(&self, text: &str, with: char) -> Result<String, Error> {
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for hit in self.find(text)? {
            let from = hit.at.start.max(done);
            if from >= hit.at.end {
                continue;
            }
            out.push_str(text.get(done..from).unwrap_or_default());
            let word = text.get(from..hit.at.end).unwrap_or_default();
            out.extend(word.chars().map(|_| with));
            done = hit.at.end;
        }
        out.push_str(text.get(done..).unwrap_or_default());
        Ok(out)
    }

    /// `spelled`: these are letters that stood alone, with gaps between them.
    fn scan<'w>(
        &'w self,
        text: &[Cell],
        spelled: bool,
        hits: &mut Vec<Hit<'w>>,
    ) -> Result<(), Error> {
        let Some(finder) = &self.finder else {
            return Ok(());
        };
        let mut found: Vec<Hit<'w>> = Vec::new();
        let mut harmless: Vec<Range<usize>> = Vec::new();
        let mut stepper = finder.find_overlapping_stepper();
        for (i, cell) in text.iter().enumerate() {
            stepper.consume(cell.key());
            for key in stepper.matches() {
                let forms = self.keys.get(key.value() as usize).cloned();
                let forms = forms.unwrap_or_default();
                for form in self.order.get(span(&forms)).unwrap_or_default() {
                    let Some(form) = self.forms.get(*form as usize) else {
                        continue;
                    };
                    let cells = self.cells.get(span(&form.cells)).unwrap_or_default();
                    let Some(from) = (i + 1).checked_sub(cells.len()) else {
                        continue;
                    };
                    let there = Place { text, from, to: i };
                    let Some(at) = there.bytes() else { continue };
                    let Some(word) = form.word else {
                        if there.is(cells) {
                            harmless.push(at);
                        }
                        continue;
                    };
                    let Some(word) = self.words.get(word as usize) else {
                        continue;
                    };
                    if word.whole && !there.whole(Gap::None) {
                        continue;
                    }
                    let hidden = spelled || !there.is(cells);
                    let act = if !hidden {
                        word.act
                    } else {
                        match word.hidden {
                            Some(act) if there.hides(cells, word.whole) => act,
                            _ => continue,
                        }
                    };
                    if hits.len() + found.len() >= MOST_HITS {
                        return Err(Error::TooMuch("hits"));
                    }
                    found.push(Hit {
                        at,
                        word,
                        hidden,
                        act,
                    });
                }
            }
        }
        // Those that begin first; and with each how far it and all before it reach.
        harmless.sort_by_key(|h| h.start);
        let mut far = 0;
        for h in &mut harmless {
            far = far.max(h.end);
            h.end = far;
        }
        hits.extend(found.into_iter().filter(|hit| {
            let before = harmless.partition_point(|h| h.start <= hit.at.start);
            let last = before.checked_sub(1).and_then(|i| harmless.get(i));
            last.is_none_or(|h| h.end < hit.at.end)
        }));
        Ok(())
    }
}

fn span(range: &Range<u32>) -> Range<usize> {
    range.start as usize..range.end as usize
}

impl Cell {
    /// What the finder looks at: one letter for all signs that may stand for it.
    fn key(&self) -> char {
        match self.c {
            '0' => 'o',
            '1' | 'l' => 'i',
            '3' => 'e',
            '4' | '@' => 'a',
            '5' | '$' => 's',
            '7' => 't',
            c => c,
        }
    }

    /// Whether it is written instead of that letter.
    fn stands_for(&self, other: char) -> bool {
        let key = self.key();
        self.c != key && !self.c.is_alphabetic() && other.is_alphabetic() && {
            other == key || (self.c == '1' && other == 'l')
        }
    }

    /// Whether this one goes on the word in which that one stands.
    fn goes_on(&self, before: &Self) -> bool {
        let letter = |c: &Self| c.c.is_alphabetic() && !wide(c.c);
        let digit = |c: &Self| c.c.is_ascii_digit();
        (letter(self) && letter(before)) || (digit(self) && digit(before))
    }
}

/// The letters of a text, with what stands between them.
fn cells(glyphs: &[Glyph]) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::with_capacity(glyphs.len());
    let (mut signs, mut line, mut end, mut pause) = (0_usize, false, false, None);
    for (i, glyph) in glyphs.iter().enumerate() {
        let c = glyph.c;
        let sign = matches!(c, '@' | '$') && {
            let next = glyphs.get(i + 1).map_or(' ', |g| g.c);
            let last = i.checked_sub(1).and_then(|i| glyphs.get(i));
            let last = last.map_or(' ', |g| g.c);
            let near = |c: char| c.is_ascii_alphabetic() || c == '$';
            let count = usize::from(near(last)) + usize::from(near(next));
            // Not in `me@example.com 5$`; `@` only within a word.
            !next.is_ascii_digit() && !last.is_ascii_digit() && count > usize::from(c == '@')
        };
        if !sign && !letter(c) {
            signs += 1;
            match c {
                '\n' | '\r' | '\u{2028}' | '\u{2029}' => line = true,
                '。' | '、' | '…' => end = true,
                '.' | ',' | '!' | '?' | ';' | ':' => pause = Some(c),
                c if c.is_whitespace() && pause.is_some() => end = true,
                _ => {}
            }
            continue;
        }
        let last = out.last_mut();
        // Between Chinese characters no space follows them.
        if pause.is_some_and(|p| p != '.') {
            end |= wide(c) || last.as_ref().is_some_and(|l| wide(l.c));
        }
        let apostrophe = signs == 1 && {
            let before = i.checked_sub(1).and_then(|i| glyphs.get(i));
            before.is_some_and(|g| matches!(g.c, '\'' | '’' | '`' | '´'))
        };
        let gap = match signs {
            0 => Gap::None,
            _ if apostrophe => Gap::Apostrophe,
            _ if signs > MOST_GAP => Gap::Far,
            _ if end => Gap::End,
            _ if line => Gap::Line,
            _ => Gap::Soft,
        };
        (signs, line, end, pause) = (0, false, false, None);
        match last {
            Some(last) if gap == Gap::None && last.c == c => {
                last.run = last.run.saturating_add(1);
                last.to = glyph.to;
            }
            _ => out.push(Cell {
                c,
                run: 1,
                gap,
                sign: i
                    .checked_sub(1)
                    .and_then(|i| glyphs.get(i))
                    .map_or(' ', |g| g.c),
                from: glyph.from,
                to: glyph.to,
            }),
        }
    }
    out
}

/// Where three letters or more stand alone, one after the other (`b a d`), as the words they make.
fn spelled(cells: &[Cell]) -> Vec<Vec<Cell>> {
    let mut out = Vec::new();
    let mut from = 0;
    for (i, cell) in cells.iter().enumerate() {
        let next = cells.get(i + 1).map_or(Gap::Far, |c| c.gap);
        let alone = (i == 0 || cell.gap != Gap::None) && next != Gap::None;
        let alone = alone && cell.run == 1 && !wide(cell.c);
        if !alone || cell.gap >= Gap::End {
            join(cells.get(from..i).unwrap_or_default(), &mut out);
            from = if alone { i } else { i + 1 };
        }
    }
    join(cells.get(from..).unwrap_or_default(), &mut out);
    out
}

/// The word these letters make; and if there are several signs between them, also the words made with one of these only: `x b-a-d`.
fn join(letters: &[Cell], out: &mut Vec<Vec<Cell>>) {
    let mut add = |letters: &[Cell]| {
        let mut word: Vec<Cell> = Vec::with_capacity(letters.len());
        for cell in letters {
            match word.last_mut().filter(|last| last.c == cell.c) {
                Some(last) => {
                    last.run = last.run.saturating_add(1);
                    last.to = cell.to;
                }
                None => word.push(Cell {
                    gap: Gap::None,
                    ..*cell
                }),
            }
        }
        if letters.len() >= 3 {
            out.push(word);
        }
    };
    add(letters);
    let sign = |i: usize| letters.get(i).map(|c| c.sign);
    let mut from = 0;
    // The sign before the first letter is not between two.
    for i in 2..=letters.len() {
        if sign(i) != sign(i - 1) {
            if from > 0 || i < letters.len() {
                add(letters.get(from..i).unwrap_or_default());
            }
            from = i - 1;
        }
    }
}

/// A part of a text that may be a word.
struct Place<'t> {
    text: &'t [Cell],
    from: usize,
    to: usize,
}

impl Place<'_> {
    fn cells(&self) -> &[Cell] {
        self.text.get(self.from..=self.to).unwrap_or_default()
    }

    fn bytes(&self) -> Option<Range<usize>> {
        let (first, last) = (self.text.get(self.from)?, self.text.get(self.to)?);
        Some(first.from as usize..last.to as usize)
    }

    /// Whether the word stands there openly.
    fn is(&self, word: &[Cell]) -> bool {
        let mut pairs = self.cells().iter().zip(word).enumerate();
        pairs.all(|(i, (here, there))| {
            let gap = (here.gap == Gap::None) == (there.gap == Gap::None) && here.gap < Gap::End;
            here.c == there.c && here.run == there.run && (i == 0 || gap)
        })
    }

    /// Whether no letter goes on before or after it. `most` is what may stand between without being an end.
    fn whole(&self, most: Gap) -> bool {
        let ends = |before: Option<&Cell>, after: Option<&Cell>| match (before, after) {
            (Some(before), Some(after)) => after.gap > most || !after.goes_on(before),
            _ => true,
        };
        let before = self.from.checked_sub(1).and_then(|i| self.text.get(i));
        ends(before, self.text.get(self.from))
            && ends(self.text.get(self.to), self.text.get(self.to + 1))
    }

    /// Whether neither a letter nor a digit stands right before or after it, Chinese and the like left aside.
    fn apart(&self) -> bool {
        let joined = |i: usize| {
            let pair = i
                .checked_sub(1)
                .and_then(|before| self.text.get(before..=i));
            pair.is_some_and(|pair| {
                pair.iter().all(|c| !wide(c.c)) && pair.last().is_some_and(|c| c.gap == Gap::None)
            })
        };
        !joined(self.from) && !joined(self.to + 1)
    }

    /// Whether there is a gap before and after it.
    fn alone(&self) -> bool {
        let gap = |i: usize| self.text.get(i).is_none_or(|cell| cell.gap != Gap::None);
        (self.from == 0 || gap(self.from)) && gap(self.to + 1)
    }

    /// Whether somebody may have hidden the word there.
    fn hides(&self, word: &[Cell], whole: bool) -> bool {
        let cells = self.cells();
        let (mut standing, mut broken) = (0, false);
        // The parts between the gaps: of one letter, of several.
        let (mut alone, mut long, mut many, mut far) = (0, 0, false, false);
        let mut part = 0;
        for (i, (here, there)) in cells.iter().zip(word).enumerate() {
            if here.c != there.c {
                if !here.stands_for(there.c) {
                    return false;
                }
                standing += usize::from(here.run);
            }
            // `good` is not `god`; `goood` may be.
            if here.run != there.run && (here.run < 3 || here.run < there.run) {
                return false;
            }
            if i > 0 && here.gap != Gap::None {
                if here.gap == Gap::Far {
                    return false;
                }
                broken |= there.gap == Gap::None;
                far |= here.gap > Gap::Soft;
                part = 0;
            }
            part += usize::from(here.run);
            many |= part > 1;
            let ends = cells.get(i + 1).is_none_or(|next| next.gap != Gap::None);
            if ends && !wide(here.c) {
                *(if part > 1 { &mut long } else { &mut alone }) += 1;
            }
        }
        // `a55` and `b4d6` are names for something, `b4dword` is not.
        let letters: usize = cells.iter().map(|c| usize::from(c.run)).sum();
        if standing > 0 && (standing * 2 > letters || whole && !self.apart()) {
            return false;
        }
        if !broken {
            return true;
        }
        let some_wide = cells.iter().any(|c| wide(c.c));
        // `b a d` is dealt with where letters stand alone.
        let enough = some_wide || (letters >= 3 && many);
        // `很大。便宜`: past the end of a sentence, or with two letters only, every letter must stand alone.
        let doubtful = far || letters < 3;
        // `as set`, `it's hit`: these are words of their own. `ba d`, `加 V.信` are not.
        enough
            && alone >= long
            && (!doubtful || (!many && self.alone()))
            && self.whole(Gap::Apostrophe)
    }
}
