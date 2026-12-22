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
    /// The word as you know it: upper and lower case, accents, full width, simplified and traditional Chinese are all the same. 100 letters and signs at most. Signs count: `c++` is not `c`, and `🍆` is a word, too.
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
    /// All forms, one after the other.
    spelling: Vec<Letter>,
    /// Finds the forms by their letters.
    letters: Finder,
    exact: Vec<Exact>,
    /// Finds those with signs in them.
    signs: Finder,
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

/// The letters of a word, looked for past everything that hides them.
#[derive(Clone)]
struct Form {
    /// Which word; none if it is one of the harmless ones.
    word: Option<u32>,
    /// Where it stands in `spelling`.
    letters: Range<u32>,
    /// Whether there are signs in the word: then its letters alone are not the word itself.
    signs: bool,
}

/// A word with signs in it, looked for as it is: `c++`, `dr. evil`.
#[derive(Clone)]
struct Exact {
    word: Option<u32>,
    /// How many letters, signs and blanks it has.
    size: u32,
}

/// A letter of a word of the list, with those that follow and are the same.
#[derive(Clone, Copy)]
struct Letter {
    c: char,
    run: u16,
    /// Whether something stands before it.
    apart: bool,
}

/// A letter of a text, with those that follow and are the same.
#[derive(Clone, Copy, Debug)]
struct Cell {
    c: char,
    run: u16,
    gap: Gap,
    /// The last sign in that gap.
    sign: char,
    /// Which glyphs these are.
    first: u32,
    last: u32,
}

/// What stands before a letter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    /// Nothing: it goes on.
    #[default]
    None,
    /// An apostrophe within a word.
    Apostrophe,
    /// Signs that nobody writes within a word but to hide it: `ra*scal`.
    Drawn,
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
    /// Makes the list ready. Keep it: that takes an eighth of a second for 100,000 words.
    pub fn new(words: impl IntoIterator<Item = Word>) -> Result<Self, Error> {
        Self::with_harmless(words, [""; 0])
    }

    /// The same with longer words, or several, in which one of the words does no harm: `Scunthorpe`, `大便利店`, `Ass. Prof.`.
    pub fn with_harmless<W, H>(words: W, harmless: H) -> Result<Self, Error>
    where
        W: IntoIterator<Item = Word>,
        H: IntoIterator,
        H::Item: AsRef<str>,
    {
        let words: Vec<Word> = words.into_iter().take(MOST_WORDS + 1).collect();
        let mut out = Self {
            words: Vec::new(),
            forms: Vec::new(),
            spelling: Vec::new(),
            letters: Finder::default(),
            exact: Vec::new(),
            signs: Finder::default(),
        };
        let mut keys = [Vec::new(), Vec::new()];
        for (i, word) in words.iter().enumerate() {
            out.add(&word.text, Some(i as u32), &mut keys)
                .ok_or(Error::BadWord(i))?;
        }
        for (i, text) in harmless.into_iter().enumerate() {
            if words.len() + i >= MOST_WORDS {
                return Err(Error::TooMuch("words"));
            }
            out.add(text.as_ref(), None, &mut keys)
                .ok_or(Error::BadHarmless(i))?;
        }
        if words.len() > MOST_WORDS {
            return Err(Error::TooMuch("words"));
        }
        out.words = words;
        let [letters, signs] = keys;
        out.letters = Finder::new(letters)?;
        out.signs = Finder::new(signs)?;
        Ok(out)
    }

    /// Takes up a word: as it is, and with those letters in Latin that look like Latin ones. None if it cannot be one.
    fn add(&mut self, text: &str, word: Option<u32>, keys: &mut [Keys; 2]) -> Option<()> {
        // Even one with an accent on every letter.
        if text.len() > MOST_LETTERS * 16 {
            return None;
        }
        let ways = [Twins::Keep, Twins::Latin].map(|twins| fold(text, twins).map(|g| closed(&g)));
        let [Ok(plain), Ok(latin)] = ways else {
            return None;
        };
        let size = plain.iter().filter(|g| !g.c.is_whitespace()).count();
        if !(1..=MOST_LETTERS).contains(&size) {
            return None;
        }
        let same = plain.iter().map(|g| g.c).eq(latin.iter().map(|g| g.c));
        let [letters, exact] = keys;
        for glyphs in [Some(plain), (!same).then_some(latin)]
            .into_iter()
            .flatten()
        {
            let signs = (glyphs.iter()).any(|g| !letter(g.c) && !g.c.is_whitespace());
            if signs {
                let key = glyphs.iter().map(|g| g.c).collect();
                exact.push((key, self.exact.len() as u32));
                self.exact.push(Exact {
                    word,
                    size: glyphs.len() as u32,
                });
                // `c++` and `f***` are not `c` and `f`, but `x-ray` may be written `xray`.
                let ends = [glyphs.first(), glyphs.last()];
                let between = ends.iter().flatten().all(|g| letter(g.c));
                let count = glyphs.iter().filter(|g| letter(g.c)).count();
                if word.is_none() || !between || count < 3 {
                    continue;
                }
            }
            let cells = cells(&glyphs);
            let key = cells.iter().map(Cell::key).collect();
            letters.push((key, self.forms.len() as u32));
            let from = self.spelling.len() as u32;
            self.spelling.extend(cells.iter().map(|cell| Letter {
                c: cell.c,
                run: cell.run,
                apart: cell.gap != Gap::None,
            }));
            self.forms.push(Form {
                word,
                letters: from..self.spelling.len() as u32,
                signs,
            });
        }
        Some(())
    }

    /// All words of the list in a text of 1 MiB at most, in the order in which they stand there.
    pub fn find(&self, text: &str) -> Result<Vec<Hit<'_>>, Error> {
        let glyphs = fold(text, Twins::Judge)?;
        let mut found = Found::default();
        self.signed(&glyphs, &mut found)?;
        let cells = cells(&glyphs);
        self.scan(&glyphs, &cells, false, &mut found)?;
        for changed in spelled(&cells).iter().chain(&doubled(&cells)) {
            self.scan(&glyphs, changed, true, &mut found)?;
        }
        Ok(found.hits())
    }

    /// The text with `with` for every letter of the words found, as long as before. It looks again, five times at most, as something new may be found where a word is gone; that may still be so if `with` is itself in the list.
    pub fn mask(&self, text: &str, with: char) -> Result<String, Error> {
        let mut out = text.to_owned();
        for _ in 0..5 {
            let hits = self.find(&out)?;
            if hits.is_empty() {
                break;
            }
            out = masked(&out, &hits, with);
        }
        Ok(out)
    }

    /// Words with signs in them, as they are.
    fn signed<'w>(&'w self, glyphs: &[Glyph], found: &mut Found<'w>) -> Result<(), Error> {
        let Some(finder) = &self.signs.finder else {
            return Ok(());
        };
        let text = closed(glyphs);
        // Whether a word may end before this one.
        let edge = |i: usize| {
            let before = i.checked_sub(1).and_then(|i| text.get(i));
            (before.zip(text.get(i))).is_none_or(|(before, after)| !goes_on(before.c, after.c))
        };
        let mut stepper = finder.find_overlapping_stepper();
        for (i, glyph) in text.iter().enumerate() {
            stepper.consume(glyph.c);
            for key in stepper.matches() {
                for number in self.signs.numbers(key.value()) {
                    let exact = self.exact.get(*number as usize);
                    let place = exact.and_then(|exact| {
                        let from = (i + 1).checked_sub(exact.size as usize)?;
                        Some((exact.word, from, text.get(from)?.at().start..glyph.at().end))
                    });
                    let Some((word, from, at)) = place else {
                        continue;
                    };
                    let Some(word) = word.and_then(|word| self.words.get(word as usize)) else {
                        found.harmless(at);
                        continue;
                    };
                    if !word.whole || (edge(from) && edge(i + 1)) {
                        found.hit(Hit {
                            at,
                            word,
                            hidden: false,
                            act: word.act,
                        })?;
                    }
                }
            }
        }
        Ok(())
    }

    /// `changed`: letters have been put together that did not stand together.
    fn scan<'w>(
        &'w self,
        glyphs: &[Glyph],
        text: &[Cell],
        changed: bool,
        found: &mut Found<'w>,
    ) -> Result<(), Error> {
        let Some(finder) = &self.letters.finder else {
            return Ok(());
        };
        let mut stepper = finder.find_overlapping_stepper();
        for (i, cell) in text.iter().enumerate() {
            stepper.consume(cell.key());
            for key in stepper.matches() {
                for number in self.letters.numbers(key.value()) {
                    let Some(form) = self.forms.get(*number as usize) else {
                        continue;
                    };
                    let letters = self.spelling.get(span(&form.letters));
                    let letters = letters.unwrap_or_default();
                    let Some(from) = (i + 1).checked_sub(letters.len()) else {
                        continue;
                    };
                    let there = Place { text, from, to: i };
                    let word = form.word.and_then(|word| self.words.get(word as usize));
                    let Some(word) = word else {
                        if there.is(letters, false) {
                            found.harmless(there.bytes(glyphs, Some(letters)));
                        }
                        continue;
                    };
                    if word.whole && !there.whole(Gap::None) {
                        continue;
                    }
                    let (hidden, act) = if !changed && !form.signs && there.is(letters, !word.whole)
                    {
                        (false, word.act)
                    } else {
                        match word.hidden {
                            Some(act) if there.hides(letters, word.whole) => (true, act),
                            _ => continue,
                        }
                    };
                    found.hit(Hit {
                        at: there.bytes(glyphs, (!hidden).then_some(letters)),
                        word,
                        hidden,
                        act,
                    })?;
                }
            }
        }
        Ok(())
    }
}

/// What has been found in a text.
#[derive(Default)]
struct Found<'w> {
    hits: Vec<Hit<'w>>,
    /// Where something harmless stands.
    harmless: Vec<Range<usize>>,
}

impl<'w> Found<'w> {
    fn hit(&mut self, hit: Hit<'w>) -> Result<(), Error> {
        if self.hits.len() >= MOST_HITS {
            return Err(Error::TooMuch("hits"));
        }
        self.hits.push(hit);
        Ok(())
    }

    /// Only what does not lie within the one before.
    fn harmless(&mut self, at: Range<usize>) {
        while self
            .harmless
            .pop_if(|h| h.start >= at.start && h.end <= at.end)
            .is_some()
        {}
        let last = self.harmless.last();
        if last.is_none_or(|h| h.start > at.start || h.end < at.end) {
            self.harmless.push(at);
        }
    }

    /// Those that do harm, each once, in their order.
    fn hits(self) -> Vec<Hit<'w>> {
        let Self {
            mut hits,
            mut harmless,
        } = self;
        // Those that begin first; and with each how far it and all before it reach.
        harmless.sort_by_key(|h| h.start);
        let mut far = 0;
        for h in &mut harmless {
            far = far.max(h.end);
            h.end = far;
        }
        hits.retain(|hit| {
            let before = harmless.partition_point(|h| h.start <= hit.at.start);
            let last = before.checked_sub(1).and_then(|i| harmless.get(i));
            last.is_none_or(|h| h.end < hit.at.end)
        });
        let word = |h: &Hit<'_>| std::ptr::from_ref(h.word);
        // What stands openly before the same as hidden.
        hits.sort_by_key(|h| (h.at.start, h.at.end, word(h), h.hidden));
        hits.dedup_by(|a, b| a.at == b.at && word(a) == word(b));
        hits
    }
}

fn masked(text: &str, hits: &[Hit<'_>], with: char) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for hit in hits {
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
    out
}

/// What is looked for, and its number.
type Keys = Vec<(String, u32)>;

/// Finds many texts at once.
#[derive(Clone, Default)]
struct Finder {
    /// None if there is nothing to find.
    finder: Option<CharwiseDoubleArrayAhoCorasick<u32>>,
    /// The numbers in the order of their texts.
    order: Vec<u32>,
    /// For each text where its numbers stand in `order`.
    texts: Vec<Range<u32>>,
}

impl Finder {
    /// One entry for all with the same text.
    fn new(mut keys: Keys) -> Result<Self, Error> {
        keys.sort_unstable();
        let mut out = Self::default();
        let mut each: Vec<(&str, u32)> = Vec::new();
        for (text, number) in &keys {
            let here = out.order.len() as u32;
            out.order.push(*number);
            let known = each.last().is_some_and(|e| e.0 == text);
            match out.texts.last_mut().filter(|_| known) {
                Some(range) => range.end = here + 1,
                None => {
                    each.push((text, out.texts.len() as u32));
                    out.texts.push(here..here + 1);
                }
            }
        }
        if !each.is_empty() {
            let finder = CharwiseDoubleArrayAhoCorasick::with_values(each);
            out.finder = Some(finder.map_err(|_| Error::TooMuch("words"))?);
        }
        Ok(out)
    }

    fn numbers(&self, text: u32) -> &[u32] {
        let range = self.texts.get(text as usize).map(span);
        range.and_then(|r| self.order.get(r)).unwrap_or_default()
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
}

/// Whether a word goes on from one letter to the next.
fn goes_on(before: char, after: char) -> bool {
    let letter = |c: char| c.is_alphabetic() && !wide(c);
    let digit = |c: char| c.is_ascii_digit();
    (letter(before) && letter(after)) || (digit(before) && digit(after))
}

/// The text with one blank for several, and none at its ends; quotation marks and dashes as on a typewriter, as telephones write others by themselves.
fn closed(glyphs: &[Glyph]) -> Vec<Glyph> {
    let mut out: Vec<Glyph> = Vec::with_capacity(glyphs.len());
    let mut blank: Option<Glyph> = None;
    for glyph in glyphs {
        if glyph.c.is_whitespace() {
            blank.get_or_insert(Glyph { c: ' ', ..*glyph }).to = glyph.to;
            continue;
        }
        let blank = blank.take().filter(|_| !out.is_empty());
        out.extend(blank);
        let c = match glyph.c {
            '\u{2018}'..='\u{201B}' | '\u{2BC}' | '`' => '\'',
            '\u{201C}'..='\u{201F}' | '«' | '»' => '"',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            c => c,
        };
        out.push(Glyph { c, ..*glyph });
    }
    out
}

/// Whether honest people write it between two letters: `ras-cal`, `ras.cal`, `(s)`.
fn honest(c: char) -> bool {
    matches!(c,
        '-' | '.' | ',' | '/' | '\\' | '\'' | '`' | '"' | ':' | ';' | '!' | '?' | '&' | '%'
        | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '¡' | '¿' | '«' | '»'
        | '\u{5BE}' | '\u{5F3}' | '\u{5F4}' | '\u{60C}' | '\u{61B}' | '\u{61F}' | '\u{6D4}'
        | '\u{2010}'..='\u{2015}' | '\u{2018}'..='\u{201F}' | '\u{2039}' | '\u{203A}'
        | '\u{2044}' | '\u{2212}' | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{301F}')
}

/// The letters of a text, with what stands between them.
fn cells(glyphs: &[Glyph]) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::with_capacity(glyphs.len());
    let (mut signs, mut line, mut end, mut pause) = (0_usize, false, false, None);
    let (mut blank, mut drawn) = (false, false);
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
            blank |= c.is_whitespace();
            drawn |= !c.is_whitespace() && !honest(c);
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
            // `14*88` is a sum.
            _ if last.as_ref().is_some_and(|l| l.c.is_ascii_digit()) && c.is_ascii_digit() => {
                Gap::Soft
            }
            _ if drawn && !blank => Gap::Drawn,
            _ => Gap::Soft,
        };
        (signs, line, end, pause) = (0, false, false, None);
        (blank, drawn) = (false, false);
        match last {
            Some(last) if gap == Gap::None && last.c == c => {
                last.run = last.run.saturating_add(1);
                last.last = i as u32;
            }
            _ => out.push(Cell {
                c,
                run: 1,
                gap,
                sign: i
                    .checked_sub(1)
                    .and_then(|i| glyphs.get(i))
                    .map_or(' ', |g| g.c),
                first: i as u32,
                last: i as u32,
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
                    last.last = cell.last;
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

/// Where a sign stands between two of the same letters, `as*set`, the part of the text around it with these put together.
fn doubled(cells: &[Cell]) -> Vec<Vec<Cell>> {
    let twice = |a: &Cell, b: &Cell| b.gap == Gap::Drawn && a.c == b.c;
    let mut out = Vec::new();
    for part in cells.chunk_by(|_, b| b.gap <= Gap::Soft) {
        if !part.array_windows().any(|[a, b]| twice(a, b)) {
            continue;
        }
        let mut whole: Vec<Cell> = Vec::with_capacity(part.len());
        for cell in part {
            match whole.last_mut().filter(|last| twice(last, cell)) {
                Some(last) => {
                    last.run = last.run.saturating_add(cell.run);
                    last.last = cell.last;
                }
                None => whole.push(*cell),
            }
        }
        out.push(whole);
    }
    out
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

    /// Where it stands in the text. With `word`, only as many letters as the word has: `坏词` in `坏坏词`.
    fn bytes(&self, glyphs: &[Glyph], word: Option<&[Letter]>) -> Range<usize> {
        let place = || {
            let (from, to) = (self.text.get(self.from)?, self.text.get(self.to)?);
            let (mut start, mut end) = (from.first, to.last);
            if let Some((first, last)) = word.and_then(|w| w.first().zip(w.last())) {
                end = end.min(to.first + u32::from(last.run) - 1);
                // Of a word of one letter only, `aaa`, the first ones.
                if self.from < self.to {
                    start += u32::from(from.run.saturating_sub(first.run));
                }
            }
            let (start, end) = (glyphs.get(start as usize)?, glyphs.get(end as usize)?);
            Some(start.at().start..end.at().end)
        };
        place().unwrap_or_default()
    }

    /// Whether the word stands there openly. `part`: it may be a part of a longer one.
    fn is(&self, word: &[Letter], part: bool) -> bool {
        let last = word.len().saturating_sub(1);
        let mut pairs = self.cells().iter().zip(word).enumerate();
        pairs.all(|(i, (here, there))| {
            let gap = (here.gap != Gap::None) == there.apart && here.gap < Gap::End;
            let more = (i == 0 || i == last) && (part || wide(here.c)) && here.run > there.run;
            here.c == there.c && (here.run == there.run || more) && (i == 0 || gap)
        })
    }

    /// Whether no letter goes on before or after it. `most` is what may stand between without being an end.
    fn whole(&self, most: Gap) -> bool {
        let ends = |before: Option<&Cell>, after: Option<&Cell>| match (before, after) {
            (Some(before), Some(after)) => after.gap > most || !goes_on(before.c, after.c),
            _ => true,
        };
        let before = self.from.checked_sub(1).and_then(|i| self.text.get(i));
        ends(before, self.text.get(self.from))
            && ends(self.text.get(self.to), self.text.get(self.to + 1))
    }

    /// Whether neither a letter nor a digit stands right before or after it, Chinese and the like left aside.
    fn apart(&self) -> bool {
        let joined = |i: usize| {
            let before = i.checked_sub(1);
            let pair = before.and_then(|before| self.text.get(before..=i));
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
    fn hides(&self, word: &[Letter], whole: bool) -> bool {
        type Pair<'c> = (&'c Cell, &'c Letter);
        let pairs: Vec<Pair<'_>> = self.cells().iter().zip(word).collect();
        let size = |pairs: &[Pair<'_>]| -> usize { pairs.iter().map(|p| p.0.run as usize).sum() };
        let letters = size(&pairs);

        // Every letter must be the right one or a digit for it. `good` is not `god`; `goood` may be.
        let right = pairs.iter().all(|(here, there)| {
            (here.c == there.c || here.stands_for(there.c))
                && (here.run == there.run || here.run > there.run.max(2))
        });
        // `a55` and `b4d6` are names for something, `b4dword` is not.
        let stands = |(here, there): &Pair<'_>| here.c != there.c;
        let standing: Vec<Pair<'_>> = pairs.iter().copied().filter(stands).collect();
        let odd = size(&standing) * 2 <= letters && (!whole || self.apart());
        if !right || !(standing.is_empty() || odd) {
            return false;
        }

        // Now what stands between the gaps. `Level 5` is not `levels`.
        let parts: Vec<&[Pair<'_>]> = pairs.chunk_by(|_, b| b.0.gap == Gap::None).collect();
        let gaps = || pairs.iter().skip(1).filter(|p| p.0.gap != Gap::None);
        let widest = gaps().map(|p| p.0.gap).max().unwrap_or_default();
        if widest == Gap::Far || parts.iter().any(|part| part.iter().all(stands)) {
            return false;
        }
        if gaps().all(|p| p.1.apart) {
            return true;
        }
        // `as set`, `it's`: these are words of their own. `ba d`, `加 V.信`, `b*ad` are not.
        let held = |_: &Pair<'_>, b: &Pair<'_>| matches!(b.0.gap, Gap::None | Gap::Drawn);
        let held: Vec<&[Pair<'_>]> = pairs.chunk_by(held).collect();
        let narrow = held.iter().filter(|part| part.iter().all(|p| !wide(p.0.c)));
        let alone = narrow.clone().filter(|part| size(part) == 1).count();
        let own = alone * 2 < narrow.count() || (held.len() == 2 && widest == Gap::Apostrophe);
        let own = own && held.len() > 1;
        // `很大。便宜`: past the end of a sentence, or with two letters only, every letter must stand alone.
        let many = parts.iter().any(|part| size(part) > 1);
        let doubtful = (widest > Gap::Soft || letters < 3) && (many || !self.alone());
        // `b a d` is dealt with where letters stand alone.
        let elsewhere = !pairs.iter().any(|p| wide(p.0.c)) && !(letters >= 3 && many);
        // `cas*inos`
        let part = !whole && held.len() == 1;
        !own && !doubtful && !elsewhere && (part || self.whole(Gap::Apostrophe))
    }
}
