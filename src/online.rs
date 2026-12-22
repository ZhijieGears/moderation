//! What is asked of a service, and what it says.

use std::ops::Range;

use http::{Request, Response};
use jiff::Timestamp;

use crate::error::Error;
use crate::fit::Fit;
use crate::fold::MOST;
use crate::kind::{Act, Kind};

/// How many letters two pieces of a long text have in common.
const OVERLAP: usize = 100;

/// A service that judges texts, pictures or both.
pub trait Provider {
    /// What it is called: `aliyun`, `tencent`, `azure`, `google`, `rekognition`.
    fn name(&self) -> &'static str;

    /// How many letters of a text it takes at once; 0 if it takes no texts.
    fn letters(&self) -> usize;

    /// What pictures it takes; none if it takes no pictures, or only addresses.
    fn fit(&self) -> Option<Fit>;

    /// Asks about a text, or a [`pieces`](Provider::pieces) of it.
    fn ask_text(&self, piece: &Piece<'_>, how: &How) -> Result<Request<Vec<u8>>, Error>;

    /// What it says about it. Give the same piece as before.
    fn said_text(&self, piece: &Piece<'_>, answer: &Response<Vec<u8>>) -> Answer;

    /// Asks about a picture.
    fn ask_picture(&self, picture: &Image<'_>, how: &How) -> Result<Request<Vec<u8>>, Error>;

    /// What it says about it.
    fn said_picture(&self, answer: &Response<Vec<u8>>) -> Answer;

    /// The text in pieces that the service takes, with some letters in common: ask about every one. No piece at all of a text of blank space.
    fn pieces<'t>(&self, text: &'t str) -> Result<Vec<Piece<'t>>, Error> {
        match self.letters() {
            0 => Err(Error::NotOffered("text")),
            most => cut(text, most),
        }
    }
}

/// A part of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece<'t> {
    /// The part.
    pub text: &'t str,
    /// Where it begins in the whole text, in bytes.
    pub from: usize,
}

/// A picture for a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Image<'p> {
    /// The file itself: JPEG or PNG are taken by all.
    File(&'p [u8]),
    /// Where the service can fetch it, `https://…`: an address that holds for some minutes only. Alibaba Cloud takes nothing else, Tencent Cloud takes both.
    At(&'p str),
}

/// What the signature of some services needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct How {
    /// The time. Alibaba Cloud, Tencent Cloud and Amazon need it.
    pub now: Timestamp,
    /// 16 to 64 letters and digits nobody can guess, new for each request. Alibaba Cloud needs it.
    pub random: String,
}

/// What the service says.
#[derive(Clone, Debug, PartialEq)]
#[must_use = "nothing may have been judged"]
pub enum Answer {
    /// It has judged. If the list is empty it found nothing.
    Judged(Vec<Finding>),
    /// It has judged a part only: what it found, and why not all.
    Half(Vec<Finding>, Said),
    /// It cannot read the picture: broken, too small, of an odd format. A visitor can bring this about.
    Unreadable(Said),
    /// Your keys, your account or your settings: nothing is judged until somebody has put it right.
    Broken(Said),
    /// The service did not say this time. Ask again.
    Unknown(Said),
}

impl Answer {
    /// For when no answer came at all.
    pub fn none() -> Self {
        Self::Unknown(Said {
            code: "no_answer".to_owned(),
            text: String::new(),
        })
    }

    /// What was found, if anything.
    pub fn findings(&self) -> &[Finding] {
        match self {
            Self::Judged(found) | Self::Half(found, _) => found,
            _ => &[],
        }
    }
}

/// Something a service found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finding {
    /// What it is about. What is not known here is [`Kind::Other`].
    pub kind: Kind,
    /// How sure the service is, 0 to 1. With Azure how bad it is. The numbers of two services are not the same thing.
    pub score: Option<f64>,
    /// What the service itself would do.
    pub advice: Option<Act>,
    /// What the service calls it, the finer name after a `/`.
    pub label: String,
    /// The words it did not like, or the text it read in the picture.
    pub words: Vec<String>,
    /// Where they stand: bytes of the whole text.
    pub at: Vec<Range<usize>>,
}

/// What the service said in its own words: for you, not for visitors.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// Its code. `damaged`, `too_large`, `half` and `no_answer` are ours.
    pub code: String,
    /// Its text.
    pub text: String,
}

/// Cuts a text so that no piece has more letters, at the end of a sentence or a word if there is one near.
fn cut(text: &str, most: usize) -> Result<Vec<Piece<'_>>, Error> {
    if text.len() > MOST {
        return Err(Error::TooMuch("text"));
    }
    let mut out: Vec<Piece<'_>> = Vec::new();
    let mut from = 0;
    while let Some(rest) = text.get(from..).filter(|r| !r.trim().is_empty()) {
        // A long blank stretch says nothing, also not where the piece before has it in part.
        let blank = rest.len() - rest.trim_start().len();
        let count = rest.get(..blank).map_or(0, |b| b.chars().count());
        if count >= OVERLAP.min(most / 5) {
            from += blank;
            continue;
        }
        let Some((end, _)) = rest.char_indices().nth(most) else {
            out.push(Piece { text: rest, from });
            break;
        };
        // The best place in the last fifth.
        let late = rest.char_indices().nth(most - most / 5).map_or(0, |c| c.0);
        let tail = rest.get(late..end).unwrap_or_default();
        let after = |fine: fn(char) -> bool| {
            let place = tail.char_indices().rfind(|(_, c)| fine(*c));
            place.map(|(i, c)| late + i + c.len_utf8())
        };
        let end = after(|c| c == '\n')
            .or_else(|| after(|c| ".!?。！？…".contains(c)))
            .or_else(|| after(char::is_whitespace))
            .unwrap_or(end);
        let piece = rest.get(..end).unwrap_or_default();
        out.push(Piece { text: piece, from });
        // Something bad may stand just where it was cut.
        let back = piece.char_indices().rev().nth(OVERLAP.min(most / 5));
        from += back.map_or(end, |c| c.0).max(1);
    }
    Ok(out)
}
