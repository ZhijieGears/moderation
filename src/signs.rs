//! Signs of advertising: addresses, long numbers, the same again and again.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::error::Error;
use crate::fold::{Glyph, Twins, fold, letter, wide};

/// How many signs may stand between two digits of one number.
const MOST_GAP: usize = 3;
/// How long something may be that is repeated.
const MOST_PERIOD: usize = 64;
const MOST_SPELLED: usize = 200;
const MOST_TOPS: usize = 5000;

/// What to look for in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signs {
    /// Words that people write for a digit, a dot or an at: `("zero", '0')`, `("dot", '.')`, `("点", '.')`, `("at", '@')`. None to begin with; 200 at most.
    pub spelled: Vec<(String, char)>,
    /// Ends of host names of which you are sure: `com`, `net`, `org`, `info` to begin with. `node.js` and `end.And` look like hosts, too.
    pub tops: Vec<String>,
    /// How many digits make a long number, 7 to begin with; 5 or more. Here and with the next two a very large number switches it off.
    pub digits: usize,
    /// How often the same letter must follow itself, 10 to begin with; 3 or more.
    pub same: usize,
    /// How often several letters must be repeated, 5 to begin with; 3 or more.
    pub times: usize,
}

impl Default for Signs {
    fn default() -> Self {
        Self {
            spelled: Vec::new(),
            tops: ["com", "net", "org", "info"].map(str::to_owned).into(),
            digits: 7,
            same: 10,
            times: 5,
        }
    }
}

/// Something found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sign {
    /// Where it stands: bytes of the text you gave.
    pub at: Range<usize>,
    /// What it is.
    pub kind: SignKind,
    /// What it says without the ways to hide it: `example.com/a`, `+8613800138000`, or what is repeated. Small letters.
    pub plain: String,
    /// Whether it can hardly be anything else. A number with a sign for money or `%` at it is not.
    pub sure: bool,
}

/// What was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignKind {
    /// A web address.
    Link,
    /// An e-mail address.
    Mail,
    /// A long number, such as one of a telephone or a chat.
    Number,
    /// The same letter or the same words again and again.
    Repeat,
}

impl SignKind {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Mail => "mail",
            Self::Number => "number",
            Self::Repeat => "repeat",
        }
    }
}

/// A sign of the text, or what a word stands for.
#[derive(Clone, Copy, Debug)]
struct Token {
    c: char,
    from: u32,
    to: u32,
    /// Whether it is written in an unusual way.
    odd: bool,
}

impl Signs {
    /// All signs in a text of 1 MiB at most, in the order in which they stand there.
    pub fn find(&self, text: &str) -> Result<Vec<Sign>, Error> {
        if self.digits < 5 {
            return Err(Error::BadField("digits"));
        }
        if self.same < 3 {
            return Err(Error::BadField("same"));
        }
        if self.times < 3 {
            return Err(Error::BadField("times"));
        }
        if self.tops.len() > MOST_TOPS {
            return Err(Error::TooMuch("tops"));
        }
        let glyphs = fold(text, Twins::Judge)?;
        let tokens = self.tokens(text, &glyphs)?;
        let mut out = Vec::new();
        self.addresses(&tokens, &mut out);
        self.numbers(&tokens, &mut out);
        self.repeats(&glyphs, &mut out);
        out.sort_by_key(|s: &Sign| (s.at.start, s.at.end, s.kind));
        Ok(out)
    }

    /// The text with the words that stand for a sign replaced, and dots and ats out of their brackets.
    fn tokens(&self, text: &str, glyphs: &[Glyph]) -> Result<Vec<Token>, Error> {
        if self.spelled.len() > MOST_SPELLED {
            return Err(Error::TooMuch("spelled"));
        }
        let mut spelled: Vec<(Vec<char>, char)> = Vec::new();
        for (word, sign) in &self.spelled {
            let word: Vec<char> = (fold(word, Twins::Keep)?.iter()).map(|g| g.c).collect();
            let fine = sign.is_ascii_digit() || matches!(sign, '.' | '@');
            if word.is_empty() || word.len() > 30 || !fine {
                return Err(Error::BadField("spelled"));
            }
            spelled.push((word, *sign));
        }
        // The longest first: `seventeen` before `seven`.
        spelled.sort_by_key(|(word, _)| std::cmp::Reverse(word.len()));
        let mut out: Vec<Token> = Vec::with_capacity(glyphs.len());
        let mut rest = glyphs;
        while let Some((glyph, after)) = rest.split_first() {
            let before = out.last().map_or(' ', |t| t.c);
            let word = spelled.iter().find(|(word, _)| {
                let same = word.iter().zip(rest).all(|(c, g)| *c == g.c);
                let next = rest.get(word.len()).map_or(' ', |g| g.c);
                let open = |inner: Option<&char>, outer: char| {
                    inner.is_some_and(|c| wide(*c) || !letter(outer) || wide(outer))
                };
                same && rest.len() >= word.len()
                    && open(word.first(), before)
                    && open(word.last(), next)
            });
            if let Some((word, sign)) = word {
                let (here, next) = rest.split_at(word.len());
                out.push(Token {
                    c: *sign,
                    from: glyph.from,
                    to: here.last().map_or(glyph.to, |g| g.to),
                    odd: true,
                });
                rest = next;
                continue;
            }
            let next = after.first().map_or(' ', |g| g.c);
            // `example。com`
            let dot = matches!(glyph.c, '。' | '・' | '·')
                && before.is_ascii_alphanumeric()
                && next.is_ascii_alphanumeric();
            let plain = text.as_bytes().get(glyph.from as usize).copied();
            out.push(Token {
                c: if dot { '.' } else { glyph.c },
                from: glyph.from,
                to: glyph.to,
                odd: plain.is_some_and(|b| !b.is_ascii()),
            });
            rest = after;
        }
        Ok(unwrapped(&out))
    }

    fn addresses(&self, tokens: &[Token], out: &mut Vec<Sign>) {
        let c = |i: usize| tokens.get(i).map_or(' ', |t| t.c);
        let tops: BTreeSet<String> = self.tops.iter().map(|t| t.to_lowercase()).collect();
        // Before `done` everything has been dealt with.
        let (mut i, mut done) = (0, 0);
        while i < tokens.len() {
            if c(i) == ':' && c(i + 1) == '/' && c(i + 2) == '/' {
                let scheme = back(tokens, i, done, |c| c.is_ascii_alphabetic());
                let end = address_end(tokens, i + 3, wide(c(i + 3)));
                if scheme < i && end > i + 3 {
                    out.extend(sign(tokens, scheme..end, SignKind::Link, true));
                    done = end;
                }
                i = end.max(i + 1);
                continue;
            }
            if !host(c(i)) {
                i += 1;
                continue;
            }
            let start = i;
            while host(c(i)) {
                i += 1;
            }
            // A dot at the end belongs to the sentence.
            let mut end = i;
            while end > start && matches!(c(end - 1), '.' | '-' | '_') {
                end -= 1;
            }
            let name = tokens.get(start..end).unwrap_or_default();
            let Some((first, top)) = ends(name) else {
                continue;
            };
            let sure = tops.contains(&top);
            if start > done && c(start - 1) == '@' {
                let user = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
                let from = back(tokens, start - 1, done, user);
                if from < start - 1 {
                    let odd = tokens.get(start - 1).is_some_and(|t| t.odd);
                    out.extend(sign(tokens, from..end, SignKind::Mail, sure || !odd));
                    done = end;
                    continue;
                }
            }
            let mut path = matches!(c(end), '/' | '?' | '#');
            path |= c(end) == ':' && c(end + 1).is_ascii_digit();
            let sure = sure || path || first == "www";
            if path {
                end = address_end(tokens, end, false);
                i = i.max(end);
            }
            // `me@example.com` with somebody else's sign for the at.
            out.extend(sign(tokens, start..end, SignKind::Link, sure));
            done = end;
        }
    }

    fn numbers(&self, tokens: &[Token], out: &mut Vec<Sign>) {
        let taken: Vec<Range<usize>> = out.iter().map(|s| s.at.clone()).collect();
        let mut taken = taken.into_iter().peekable();
        let mut number = Number::default();
        for (i, token) in tokens.iter().enumerate() {
            while taken.next_if(|t| t.end <= token.from as usize).is_some() {}
            if taken.peek().is_some_and(|t| t.start <= token.from as usize) {
                out.extend(number.close(tokens, self.digits));
                continue;
            }
            match numeral(token.c) {
                Some(digit) => number.push(i, digit, token.odd || !token.c.is_ascii_digit()),
                None if number.digits.is_empty() => {}
                None => {
                    number.gap.push(token.c);
                    let letters = number.gap.iter().filter(|c| letter(**c)).count();
                    let has = |fine: fn(char) -> bool| number.gap.iter().any(|c| fine(*c));
                    // `12345678, $5` are two.
                    let ends = has(|c| matches!(c, '\n' | '\r' | ':' | ';'))
                        || (has(money) && has(char::is_whitespace));
                    let foreign = letter(token.c) && !token.c.is_ascii_alphabetic();
                    if letters > 1 || ends || foreign || number.gap.len() > MOST_GAP {
                        out.extend(number.close(tokens, self.digits));
                    }
                }
            }
        }
        out.extend(number.close(tokens, self.digits));
    }

    fn repeats(&self, glyphs: &[Glyph], out: &mut Vec<Sign>) {
        let mut taken = vec![false; glyphs.len()];
        for period in 1..=MOST_PERIOD.min(glyphs.len()) {
            let times = if period == 1 { self.same } else { self.times };
            let whole = period.saturating_mul(times);
            // How many must be the same as those before. After the last time a blank or comma may be missing, `no no no`: that is seen below.
            let least = whole - period * 2 + 1;
            let later = glyphs.get(period..).unwrap_or_default();
            // How many glyphs up to here are the same as those one period before.
            let mut same = 0;
            for i in 0..=later.len() {
                let pair = later.get(i).zip(glyphs.get(i));
                if pair.is_some_and(|(a, b)| a.c == b.c) {
                    same += 1;
                    continue;
                }
                let run = i - same..i + period;
                let enough = same >= least;
                same = 0;
                if !enough {
                    continue;
                }
                let unit = glyphs.get(run.start..run.start + period);
                let unit: String = unit.unwrap_or_default().iter().map(|g| g.c).collect();
                let missing = whole.saturating_sub(run.len());
                if unit.chars().rev().take(missing).any(letter) {
                    continue;
                }
                // Lines of `-----` and `. . . .` are only for the eye.
                let says = |c: char| {
                    letter(c)
                        || matches!(c, '!' | '?' | '$')
                        || (!c.is_ascii() && !c.is_whitespace() && !line(c))
                };
                let known = taken.get(run.clone()).unwrap_or_default().contains(&true);
                if known || !unit.chars().any(says) {
                    continue;
                }
                let (Some(first), Some(last)) = (glyphs.get(run.start), glyphs.get(run.end - 1))
                else {
                    continue;
                };
                out.push(Sign {
                    at: first.at().start..last.at().end,
                    kind: SignKind::Repeat,
                    plain: unit.trim().to_owned(),
                    sure: true,
                });
                if let Some(taken) = taken.get_mut(run) {
                    taken.fill(true);
                }
            }
        }
    }
}

/// Signs from which lines are drawn.
fn line(c: char) -> bool {
    matches!(c, '\u{2010}'..='\u{2015}' | '\u{2500}'..='\u{259F}' | '。' | '、' | '・' | '…')
}

/// `[.]`, `( at )` and ` . ` as one sign, without what is around them.
fn unwrapped(tokens: &[Token]) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut rest = tokens;
    while let Some((token, mut after)) = rest.split_first() {
        rest = after;
        if !matches!(token.c, '.' | '@') {
            out.push(*token);
            continue;
        }
        let blank = |t: &Token| t.c == ' ';
        let left = out.len() - out.iter().rev().take_while(|t| blank(t)).count();
        let right = after.iter().take_while(|t| blank(t)).count();
        let open = left.checked_sub(1).and_then(|i| out.get(i)).map(|t| t.c);
        let close = after.get(right).map(|t| t.c);
        let bracket = matches!(
            (open, close),
            (Some('('), Some(')')) | (Some('['), Some(']')) | (Some('{'), Some('}'))
        );
        let spaced = left < out.len() && right > 0;
        // `see. And` keeps its space; `example dot com` and `example . com` lose theirs.
        if bracket || spaced || token.odd {
            let cut = if bracket { left - 1 } else { left };
            let blanks = out.get(..cut).unwrap_or_default().iter().rev();
            out.truncate(cut - blanks.take_while(|t| bracket && blank(t)).count());
            after = after
                .get(right + usize::from(bracket)..)
                .unwrap_or_default();
            if bracket {
                let blanks = after.iter().take_while(|t| blank(t)).count();
                after = after.get(blanks..).unwrap_or_default();
            }
            rest = after;
            out.push(Token {
                odd: true,
                ..*token
            });
        } else {
            out.push(*token);
        }
    }
    out
}

fn host(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// Where the stretch of such signs begins that ends before `i`.
fn back(tokens: &[Token], i: usize, least: usize, fine: impl Fn(char) -> bool) -> usize {
    let before = tokens.get(least..i).unwrap_or_default();
    i - before.iter().rev().take_while(|t| fine(t.c)).count()
}

/// The first and the last part of a host name; none if it cannot be one.
fn ends(name: &[Token]) -> Option<(String, String)> {
    let mut parts = name.split(|t| t.c == '.');
    let text = |part: &[Token]| part.iter().map(|t| t.c).collect::<String>();
    let first = parts.next().map(text)?;
    let top = parts.next_back().map(text)?;
    let whole = !first.is_empty() && parts.all(|p| !p.is_empty());
    let letters = top.chars().all(|c| c.is_ascii_alphabetic()) || top.starts_with("xn--");
    (whole && letters && (2..=63).contains(&top.len())).then_some((first, top))
}

/// Where an address ends that goes on at `i`. `any`: whether its host is in Chinese or the like.
fn address_end(tokens: &[Token], i: usize, any: bool) -> usize {
    let rest = tokens.get(i..).unwrap_or_default();
    let inside = |t: &&Token| {
        (t.c.is_ascii_graphic() && !matches!(t.c, '<' | '>' | '"' | '\'' | '`'))
            || (letter(t.c) && (any || !wide(t.c)))
    };
    let mut end = i + rest.iter().take_while(inside).count();
    let last = |end: usize| tokens.get(end - 1).map_or(' ', |t| t.c);
    while end > i && matches!(last(end), '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']') {
        end -= 1;
    }
    end
}

fn sign(tokens: &[Token], range: Range<usize>, kind: SignKind, sure: bool) -> Option<Sign> {
    let tokens = tokens.get(range)?;
    Some(Sign {
        at: tokens.first()?.from as usize..tokens.last()?.to as usize,
        kind,
        plain: tokens.iter().map(|t| t.c).collect(),
        sure,
    })
}

/// A digit, also a Chinese one.
fn numeral(c: char) -> Option<char> {
    Some(match c {
        '0'..='9' => c,
        '零' | '〇' => '0',
        '一' | '壹' | '幺' => '1',
        '二' | '贰' => '2',
        '三' | '叁' => '3',
        '四' | '肆' => '4',
        '五' | '伍' => '5',
        '六' | '陆' => '6',
        '七' | '柒' => '7',
        '八' | '捌' => '8',
        '九' | '玖' => '9',
        _ => return None,
    })
}

/// A number while it is read.
#[derive(Default)]
struct Number {
    from: usize,
    to: usize,
    digits: String,
    /// How many digits stand together, and what stands before them.
    groups: Vec<(usize, Vec<char>)>,
    /// What has been read since the last digit.
    gap: Vec<char>,
    odd: usize,
}

impl Number {
    fn push(&mut self, i: usize, digit: char, odd: bool) {
        if self.digits.is_empty() {
            self.from = i;
        }
        let gap = std::mem::take(&mut self.gap);
        match self.groups.last_mut().filter(|_| gap.is_empty()) {
            Some((count, _)) => *count += 1,
            None => self.groups.push((1, gap)),
        }
        self.digits.push(digit);
        self.to = i;
        self.odd += usize::from(odd);
    }

    /// The number, if it is a long one; and begins anew.
    fn close(&mut self, tokens: &[Token], least: usize) -> Option<Sign> {
        let this = std::mem::take(self);
        let count = this.digits.len();
        if count < least || this.ordinary() {
            return None;
        }
        let before = this.from.checked_sub(1).and_then(|i| tokens.get(i));
        let plus = before.is_some_and(|t| t.c == '+');
        let from = this.from - usize::from(plus);
        let mut sign = sign(tokens, from..this.to + 1, SignKind::Number, false)?;
        // Written in two ways, `138零零1③8`, or in circles.
        let hidden = this.odd > 0;
        // Perhaps with a blank between.
        let near = |next: Option<usize>, one_more: Option<usize>| {
            let c = |i: Option<usize>| i.and_then(|i| tokens.get(i)).map_or(' ', |t| t.c);
            money(if c(next) == ' ' { c(one_more) } else { c(next) })
        };
        let amount = near(this.from.checked_sub(1), this.from.checked_sub(2))
            || near(Some(this.to + 1), Some(this.to + 2));
        let number = hidden || plus || (this.grouped() && !this.day());
        sign.sure = this.joined() && number && !amount;
        sign.plain = if plus {
            format!("+{}", this.digits)
        } else {
            this.digits
        };
        Some(sign)
    }

    /// Whether what stands between the groups is what one writes within a number, and not `2.5, 13.75`.
    fn joined(&self) -> bool {
        let gaps: BTreeSet<&[char]> = (self.groups.iter().skip(1)).map(|g| &*g.1).collect();
        let fine = |c: &char| {
            matches!(
                c,
                ' ' | '-' | '.' | '/' | '(' | ')' | '\u{2010}'..='\u{2015}'
            )
        };
        gaps.len() <= 2 && gaps.iter().all(|gap| gap.iter().all(fine))
    }

    /// Whether it is in one piece, or in groups as those of a telephone number.
    fn grouped(&self) -> bool {
        let groups = self.groups.len();
        let small = self.groups.iter().skip(1).any(|g| g.0 < 2);
        groups == 1 || (groups <= 5 && !small && (9..=15).contains(&self.digits.len()))
    }

    /// Whether eight digits without a gap may be a day.
    fn day(&self) -> bool {
        let part = |range: Range<usize>| self.digits.get(range).and_then(|p| p.parse().ok());
        self.digits.len() == 8 && self.groups.len() == 1 && {
            date(part(0..4), part(4..6), part(6..8)) || date(part(4..8), part(2..4), part(0..2))
        }
    }

    /// Whether it is a day, a sum of money, a fraction or an address of a computer.
    fn ordinary(&self) -> bool {
        let sizes: Vec<usize> = self.groups.iter().map(|g| g.0).collect();
        let gaps: Vec<Option<char>> = (self.groups.iter().skip(1))
            .map(|g| g.1.first().copied().filter(|_| g.1.len() == 1))
            .collect();
        let mut from = 0;
        let mut values = Vec::new();
        for size in &sizes {
            let digits = self.digits.get(from..from + size).unwrap_or_default();
            values.push(digits.parse::<u32>().ok());
            from += size;
        }
        let same = |of: &[char]| gaps.iter().all(|g| g.is_some_and(|g| of.contains(&g)));
        if gaps.is_empty() {
            return false;
        }
        if let (&[a, b, c, ..], &[Some(x), Some(y), ..]) = (values.as_slice(), gaps.as_slice())
            && x == y
            && matches!(x, '-' | '/' | '.')
            && (date(a, b, c) || date(c, b, a) || date(c, a, b))
        {
            // With an hour after it, perhaps.
            return sizes.len() <= 4;
        }
        if !same(&['.', ',', '\'']) {
            return false;
        }
        let first = sizes.first().is_some_and(|s| *s <= 3);
        let inner = sizes.get(1..sizes.len() - 1).unwrap_or_default();
        let last = sizes.last().is_some_and(|s| *s <= 3);
        sizes.len() == 2
            || (first && last && inner.iter().all(|s| *s == 3))
            || (sizes.len() == 4 && values.iter().all(|v| v.is_some_and(|v| v < 256)))
    }
}

/// Whether an amount is written with this sign.
fn money(c: char) -> bool {
    matches!(c,
        '$' | '%' | '‰' | '¢'..='¥' | '\u{58F}' | '\u{60B}' | '\u{9F2}' | '\u{9F3}' | '\u{9FB}'
        | '\u{AF1}' | '\u{BF9}' | '\u{E3F}' | '\u{17DB}' | '\u{20A0}'..='\u{20CF}')
}

fn date(year: Option<u32>, month: Option<u32>, day: Option<u32>) -> bool {
    year.is_some_and(|y| (1900..2100).contains(&y))
        && month.is_some_and(|m| (1..=12).contains(&m))
        && day.is_some_and(|d| (1..=31).contains(&d))
}
